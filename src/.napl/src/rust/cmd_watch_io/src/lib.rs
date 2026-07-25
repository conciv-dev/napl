//! The `napl watch <target>` command: toolchain-owned auto-compile.
//!
//! Filesystem events on the prompt files are debounced into bursts; when a burst
//! settles, the same gen code path runs, scoped to the changed modules. The
//! `--once` mode is the deterministic seam: a single gen pass over whatever is
//! currently pending, so a scenario can pin the output without racing real
//! filesystem events. Every path prints or spawns work, so this is an I/O shell,
//! not a pure module.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use extensions::is_prompt_file;
use paths_core::{rel_to, resolve_paths};
use schemas_frontmatter::parse_frontmatter;
use state_io::load_prompt_aliases;
use watch_filter::is_ignored;

/// The three outcomes of waiting for the next batch of filesystem events.
pub enum WatchPoll {
    /// A batch of changed paths arrived, possibly including non-prompt files.
    Event(Vec<PathBuf>),
    /// The wait timed out with no event; keep waiting.
    Idle,
    /// The event source is gone; stop watching.
    Closed,
}

/// The responsiveness poll: how long a single wait blocks before the loop gets a
/// chance to notice the stop signal.
const TICK_MS: u64 = 200;

/// The single line printed by [`run_once`].
fn once_announcement(target: &str) -> String {
    format!("watch   {} (once) — running gen for pending changes", target)
}

/// The single line printed when the watch loop starts.
fn loop_announcement(target: &str, debounce_ms: u64) -> String {
    format!(
        "watch   {} — watching prompt files (debounce {}ms). Press Ctrl-C to stop.",
        target, debounce_ms
    )
}

/// The line printed for each changed prompt path (two spaces after `change`).
fn change_line(rel: &str) -> String {
    format!("change  {}", rel)
}

/// The line printed to standard error when a gen pass fails.
fn error_line(error: &str) -> String {
    format!("napl: {}", error)
}

/// Insert every prompt path of `batch` into `changed`, skipping ignored paths.
fn collect_prompt_paths(
    batch: &[PathBuf],
    root: &Path,
    aliases: &[String],
    changed: &mut BTreeSet<PathBuf>,
) {
    let borrowed: Vec<&str> = aliases.iter().map(|alias| alias.as_str()).collect();
    for path in batch {
        if is_ignored(path, root) {
            continue;
        }
        let name = path.to_string_lossy();
        if is_prompt_file(&name, Some(&borrowed)) {
            changed.insert(path.clone());
        }
    }
}

/// The modules declared by `changed`, reported as they are collected. A path
/// that cannot be read or parsed is still printed but contributes no module.
fn changed_modules(root: &Path, changed: &BTreeSet<PathBuf>) -> BTreeSet<String> {
    let mut modules = BTreeSet::new();
    for path in changed {
        println!("{}", change_line(&rel_to(root, path)));
        if let Ok(raw) = std::fs::read_to_string(path) {
            if let Ok(parsed) = parse_frontmatter(&raw) {
                modules.insert(parsed.frontmatter.module);
            }
        }
    }
    modules
}

/// Report the changed paths, then run one gen pass per declared module, honoring
/// the `module` scope. Gen failures are printed and do not stop the remaining
/// modules.
fn run_gen_for_changed(
    root: &Path,
    changed: &BTreeSet<PathBuf>,
    module: Option<&str>,
    run_gen: &dyn Fn(Option<&str>) -> Result<i32, String>,
) {
    let mut modules = changed_modules(root, changed);
    if let Some(scope) = module {
        modules.retain(|name| name == scope);
    }
    for name in &modules {
        if let Err(error) = run_gen(Some(name)) {
            eprintln!("{}", error_line(&error));
        }
    }
}

/// The deterministic single-pass mode: announce, then hand off to the injected
/// gen dispatch, passing its result through unchanged.
pub fn run_once(
    root: &Path,
    target: &str,
    module: Option<&str>,
    run_gen: &dyn Fn(Option<&str>) -> Result<i32, String>,
) -> Result<i32, String> {
    let _ = root;
    println!("{}", once_announcement(target));
    run_gen(module)
}

/// The real watch loop: debounce event bursts into a sorted set of changed
/// prompt paths and run gen for the modules they declare, until the stop signal
/// drops or the event source closes.
pub fn run_loop(
    root: &Path,
    target: &str,
    module: Option<&str>,
    debounce_ms: u64,
    run_gen: &dyn Fn(Option<&str>) -> Result<i32, String>,
    poll_event: &dyn Fn(u64) -> WatchPoll,
    running: &dyn Fn() -> bool,
) -> Result<i32, String> {
    let aliases = load_prompt_aliases(&resolve_paths(root).lock_path);
    println!("{}", loop_announcement(target, debounce_ms));

    while running() {
        let batch = match poll_event(TICK_MS) {
            WatchPoll::Idle => continue,
            WatchPoll::Closed => break,
            WatchPoll::Event(paths) => paths,
        };

        let mut changed = BTreeSet::new();
        collect_prompt_paths(&batch, root, &aliases, &mut changed);
        while let WatchPoll::Event(next) = poll_event(debounce_ms) {
            collect_prompt_paths(&next, root, &aliases, &mut changed);
            if !running() {
                break;
            }
        }

        if changed.is_empty() {
            continue;
        }
        run_gen_for_changed(root, &changed, module, run_gen);
    }

    println!("watch stopped.");
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn temp_root(label: &str) -> PathBuf {
        let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "napl-cmd-watch-io-{}-{}-{}",
            std::process::id(),
            label,
            unique
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp root");
        dir
    }

    fn write_prompt(root: &Path, name: &str, module: &str) -> PathBuf {
        let path = root.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("prompt dir");
        }
        fs::write(&path, format!("---\nmodule: {}\n---\nbody\n", module)).expect("prompt");
        path
    }

    /// A gen dispatch that records its scopes and replays a script of results.
    struct Gen {
        scopes: RefCell<Vec<Option<String>>>,
        results: RefCell<Vec<Result<i32, String>>>,
    }

    impl Gen {
        fn new(results: Vec<Result<i32, String>>) -> Gen {
            Gen {
                scopes: RefCell::new(Vec::new()),
                results: RefCell::new(results),
            }
        }

        fn call(&self, scope: Option<&str>) -> Result<i32, String> {
            self.scopes
                .borrow_mut()
                .push(scope.map(|name| name.to_string()));
            let mut results = self.results.borrow_mut();
            if results.is_empty() {
                Ok(0)
            } else {
                results.remove(0)
            }
        }

        fn scopes(&self) -> Vec<Option<String>> {
            self.scopes.borrow().clone()
        }
    }

    /// A poll source that replays a script of outcomes, recording its timeouts,
    /// and reports `Closed` once the script runs out.
    struct Poller {
        script: RefCell<Vec<WatchPoll>>,
        timeouts: RefCell<Vec<u64>>,
    }

    impl Poller {
        fn new(script: Vec<WatchPoll>) -> Poller {
            Poller {
                script: RefCell::new(script),
                timeouts: RefCell::new(Vec::new()),
            }
        }

        fn poll(&self, timeout: u64) -> WatchPoll {
            self.timeouts.borrow_mut().push(timeout);
            let mut script = self.script.borrow_mut();
            if script.is_empty() {
                WatchPoll::Closed
            } else {
                script.remove(0)
            }
        }

        fn timeouts(&self) -> Vec<u64> {
            self.timeouts.borrow().clone()
        }
    }

    #[test]
    fn the_once_announcement_names_the_target() {
        assert_eq!(
            once_announcement("rust"),
            "watch   rust (once) — running gen for pending changes"
        );
    }

    #[test]
    fn the_loop_announcement_names_the_target_and_the_debounce() {
        assert_eq!(
            loop_announcement("react", 300),
            "watch   react — watching prompt files (debounce 300ms). Press Ctrl-C to stop."
        );
    }

    #[test]
    fn the_change_line_has_two_spaces_and_the_error_line_is_prefixed() {
        assert_eq!(change_line("src/a.napl"), "change  src/a.napl");
        assert_eq!(error_line("boom"), "napl: boom");
    }

    #[test]
    fn run_once_passes_the_scope_and_the_exit_code_through() {
        let root = temp_root("once-ok");
        let gen = Gen::new(vec![Ok(7)]);
        let code = run_once(&root, "rust", Some("alpha"), &|scope| gen.call(scope))
            .expect("gen succeeded");
        assert_eq!(code, 7);
        assert_eq!(gen.scopes(), vec![Some("alpha".to_string())]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn run_once_passes_the_error_string_through_unchanged() {
        let root = temp_root("once-err");
        let gen = Gen::new(vec![Err("gen exploded".to_string())]);
        let error = run_once(&root, "rust", None, &|scope| gen.call(scope))
            .expect_err("gen failed");
        assert_eq!(error, "gen exploded");
        assert_eq!(gen.scopes(), vec![None]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn collecting_keeps_only_unignored_prompt_paths_deduplicated_and_sorted() {
        let root = PathBuf::from("/proj");
        let batch = vec![
            PathBuf::from("/proj/src/b.napl"),
            PathBuf::from("/proj/src/a.napl"),
            PathBuf::from("/proj/src/a.napl"),
            PathBuf::from("/proj/src/notes.md"),
            PathBuf::from("/proj/.napl/src/rust/lib.rs"),
            PathBuf::from("/proj/node_modules/dep/x.napl"),
        ];
        let mut changed = BTreeSet::new();
        collect_prompt_paths(&batch, &root, &[], &mut changed);
        assert_eq!(
            changed.into_iter().collect::<Vec<_>>(),
            vec![
                PathBuf::from("/proj/src/a.napl"),
                PathBuf::from("/proj/src/b.napl"),
            ]
        );
    }

    #[test]
    fn collecting_honors_the_configured_aliases() {
        let root = PathBuf::from("/proj");
        let batch = vec![PathBuf::from("/proj/src/a.prompt")];
        let mut changed = BTreeSet::new();
        collect_prompt_paths(&batch, &root, &[], &mut changed);
        assert!(changed.is_empty());

        collect_prompt_paths(
            &batch,
            &root,
            &[".prompt".to_string()],
            &mut changed,
        );
        assert_eq!(changed.len(), 1);
    }

    #[test]
    fn a_burst_runs_gen_once_per_declared_module_in_order() {
        let root = temp_root("burst");
        let alpha = write_prompt(&root, "src/alpha.napl", "alpha");
        let beta = write_prompt(&root, "src/beta.napl", "beta");

        let gen = Gen::new(vec![]);
        let poller = Poller::new(vec![
            WatchPoll::Event(vec![beta.clone()]),
            WatchPoll::Event(vec![alpha.clone()]),
            WatchPoll::Idle,
        ]);
        let code = run_loop(
            &root,
            "rust",
            None,
            250,
            &|scope| gen.call(scope),
            &|timeout| poller.poll(timeout),
            &|| true,
        )
        .expect("loop ended cleanly");

        assert_eq!(code, 0);
        assert_eq!(
            gen.scopes(),
            vec![Some("alpha".to_string()), Some("beta".to_string())]
        );
        // The first wait is the responsiveness tick, the debounce waits follow.
        assert_eq!(poller.timeouts(), vec![200, 250, 250, 200]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_module_scope_drops_every_other_module() {
        let root = temp_root("scope");
        let alpha = write_prompt(&root, "src/alpha.napl", "alpha");
        let beta = write_prompt(&root, "src/beta.napl", "beta");

        let gen = Gen::new(vec![]);
        let poller = Poller::new(vec![WatchPoll::Event(vec![alpha, beta]), WatchPoll::Idle]);
        run_loop(
            &root,
            "rust",
            Some("beta"),
            10,
            &|scope| gen.call(scope),
            &|timeout| poller.poll(timeout),
            &|| true,
        )
        .expect("loop ended cleanly");

        assert_eq!(gen.scopes(), vec![Some("beta".to_string())]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_unparsable_prompt_contributes_no_module_and_gen_is_skipped() {
        let root = temp_root("unparsable");
        let path = root.join("broken.napl");
        fs::write(&path, "no frontmatter here").expect("broken prompt");
        let missing = root.join("gone.napl");

        let gen = Gen::new(vec![]);
        let poller = Poller::new(vec![WatchPoll::Event(vec![path, missing]), WatchPoll::Idle]);
        run_loop(
            &root,
            "rust",
            None,
            10,
            &|scope| gen.call(scope),
            &|timeout| poller.poll(timeout),
            &|| true,
        )
        .expect("loop ended cleanly");

        assert!(gen.scopes().is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_burst_with_no_prompt_paths_never_reaches_gen() {
        let root = temp_root("nonprompt");
        let noise = root.join("README.md");
        fs::write(&noise, "hi").expect("noise");

        let gen = Gen::new(vec![]);
        let poller = Poller::new(vec![WatchPoll::Event(vec![noise]), WatchPoll::Idle]);
        run_loop(
            &root,
            "rust",
            None,
            10,
            &|scope| gen.call(scope),
            &|timeout| poller.poll(timeout),
            &|| true,
        )
        .expect("loop ended cleanly");

        assert!(gen.scopes().is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_failing_gen_pass_does_not_stop_the_remaining_modules() {
        let root = temp_root("gen-error");
        let alpha = write_prompt(&root, "src/alpha.napl", "alpha");
        let beta = write_prompt(&root, "src/beta.napl", "beta");

        let gen = Gen::new(vec![Err("alpha failed".to_string()), Ok(0)]);
        let poller = Poller::new(vec![WatchPoll::Event(vec![alpha, beta]), WatchPoll::Idle]);
        let code = run_loop(
            &root,
            "rust",
            None,
            10,
            &|scope| gen.call(scope),
            &|timeout| poller.poll(timeout),
            &|| true,
        )
        .expect("loop ended cleanly");

        assert_eq!(code, 0);
        assert_eq!(
            gen.scopes(),
            vec![Some("alpha".to_string()), Some("beta".to_string())]
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_closed_source_stops_the_loop_without_polling_again() {
        let root = temp_root("closed");
        let gen = Gen::new(vec![]);
        let poller = Poller::new(vec![WatchPoll::Closed]);
        let code = run_loop(
            &root,
            "rust",
            None,
            50,
            &|scope| gen.call(scope),
            &|timeout| poller.poll(timeout),
            &|| true,
        )
        .expect("loop ended cleanly");

        assert_eq!(code, 0);
        assert_eq!(poller.timeouts(), vec![200]);
        assert!(gen.scopes().is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_dropped_stop_signal_ends_the_loop_before_the_first_poll() {
        let root = temp_root("stopped");
        let gen = Gen::new(vec![]);
        let poller = Poller::new(vec![WatchPoll::Event(vec![PathBuf::from("a.napl")])]);
        let code = run_loop(
            &root,
            "rust",
            None,
            50,
            &|scope| gen.call(scope),
            &|timeout| poller.poll(timeout),
            &|| false,
        )
        .expect("loop ended cleanly");

        assert_eq!(code, 0);
        assert!(poller.timeouts().is_empty());
        assert!(gen.scopes().is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn debouncing_stops_as_soon_as_the_stop_signal_drops() {
        let root = temp_root("debounce-stop");
        let alpha = write_prompt(&root, "src/alpha.napl", "alpha");

        let ticks = std::cell::Cell::new(0usize);
        let gen = Gen::new(vec![]);
        let poller = Poller::new(vec![
            WatchPoll::Event(vec![alpha.clone()]),
            WatchPoll::Event(vec![alpha.clone()]),
            WatchPoll::Event(vec![alpha]),
        ]);
        run_loop(
            &root,
            "rust",
            None,
            10,
            &|scope| gen.call(scope),
            &|timeout| poller.poll(timeout),
            &|| {
                let seen = ticks.get();
                ticks.set(seen + 1);
                // True for the loop guard, then false once debouncing asks.
                seen == 0
            },
        )
        .expect("loop ended cleanly");

        // The tick poll plus exactly one debounce poll: the burst then settles.
        assert_eq!(poller.timeouts(), vec![200, 10]);
        assert_eq!(gen.scopes(), vec![Some("alpha".to_string())]);
        let _ = fs::remove_dir_all(&root);
    }
}
