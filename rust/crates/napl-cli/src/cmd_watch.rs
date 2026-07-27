//! `napl watch <target>`: toolchain-owned auto-compile. The announce, debounce,
//! and gen-dispatch flow is the NAPL-generated `cmd_watch_io` crate; this shell
//! owns the filesystem-watcher and Ctrl-C wiring the generated loop injects, builds
//! the gen-dispatch closure, and maps its error string to `CliError`. The unit
//! corpus below rides along as the regression net.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;

use cmd_watch_io::WatchPoll;

use crate::cmd_gen::{self, GenArgs};
use crate::error::{CliError, CliResult};

/// Arguments for the watch command.
pub struct WatchArgs<'a> {
    /// The target language.
    pub target: &'a str,
    /// Scope to a single module by name.
    pub module: Option<&'a str>,
    /// Debounce window in milliseconds.
    pub debounce: u64,
    /// Process the currently-pending changes once, then exit (deterministic).
    pub once: bool,
}

/// Run watch.
pub fn run(root: &Path, args: &WatchArgs) -> CliResult<i32> {
    let run_gen = |scope: Option<&str>| -> Result<i32, String> {
        cmd_gen::run(
            root,
            &GenArgs {
                target: args.target,
                force: false,
                full: false,
                module: scope,
                model: None,
            },
        )
        .map_err(|error| error.0)
    };
    if args.once {
        return cmd_watch_io::run_once(root, args.target, args.module, &run_gen)
            .map_err(CliError::new);
    }
    run_loop(root, args, &run_gen)
}

fn run_loop(
    root: &Path,
    args: &WatchArgs,
    run_gen: &dyn Fn(Option<&str>) -> Result<i32, String>,
) -> CliResult<i32> {
    use notify::{RecursiveMode, Watcher};

    let (tx, rx) = channel::<notify::Event>();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(event) = res {
            let _ = tx.send(event);
        }
    })
    .map_err(|e| CliError::new(format!("could not start the filesystem watcher: {e}")))?;
    watcher
        .watch(root, RecursiveMode::Recursive)
        .map_err(|e| CliError::new(format!("could not watch {}: {e}", root.to_string_lossy())))?;

    let running = Arc::new(AtomicBool::new(true));
    {
        let running = Arc::clone(&running);
        ctrlc::set_handler(move || running.store(false, Ordering::SeqCst))
            .map_err(|e| CliError::new(format!("could not install the Ctrl-C handler: {e}")))?;
    }

    let poll_event = |timeout_ms: u64| -> WatchPoll {
        match rx.recv_timeout(Duration::from_millis(timeout_ms)) {
            Ok(event) => WatchPoll::Event(event.paths),
            Err(RecvTimeoutError::Timeout) => WatchPoll::Idle,
            Err(RecvTimeoutError::Disconnected) => WatchPoll::Closed,
        }
    };
    let is_running = || running.load(Ordering::SeqCst);

    cmd_watch_io::run_loop(
        root,
        args.target,
        args.module,
        args.debounce,
        run_gen,
        &poll_event,
        &is_running,
    )
    .map_err(CliError::new)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use watch_filter::is_ignored;

    #[test]
    fn ignores_paths_under_toolchain_and_vcs_dirs() {
        let root = Path::new("/proj");
        assert!(is_ignored(&root.join("node_modules/dep.js"), root));
        assert!(is_ignored(&root.join(".napl/src/rust/x.rs"), root));
        assert!(is_ignored(&root.join(".git/HEAD"), root));
        assert!(is_ignored(&root.join("src/a/.napl/b"), root));
    }

    #[test]
    fn keeps_ordinary_prompt_paths() {
        let root = Path::new("/proj");
        assert!(!is_ignored(&root.join("examples/greeting.napl"), root));
        assert!(!is_ignored(&root.join("src/lib.rs"), root));
    }
}
