//! The `napl status` command over the content-addressed store.
//!
//! The store-backed I/O shell for `napl status`: it runs the startup recovery
//! pass, heals moved generated files by recording `move` events, discovers
//! every prompt in the project, rejects duplicate module declarations, and
//! prints one status line per prompt classified at HEAD. The exit code is `1`
//! when any prompt is in a drift or unattributed state and `0` otherwise. Every
//! path reads or writes the real filesystem or the store, so this module
//! declares no given/expect corpus; its behavior is pinned by the conformance
//! suite's status scenarios.

use std::path::Path;

use discovery_core::find_duplicate_module;
use paths_core::{rel_to, resolve_paths};
use paths_walk::find_prompt_files;
use schemas_frontmatter::{parse_frontmatter, FrontmatterError};
use statusclass_io::classify_at_head;
use store_io::DiskProvider;

const MISSING_FRONTMATTER: &str =
    "missing YAML frontmatter: a prompt file must start with a --- delimited block";

const EMPTY_MODULE: &str = "module must not be empty";

const PROMPT_ALIASES_KEY: &str = "\"promptAliases\"";

const CURATED_PROMPT_ALIASES: [&str; 6] = [
    ".\u{1F9D1}",
    ".\u{1F9D3}",
    ".\u{1F464}",
    ".\u{1F468}",
    ".\u{1F469}",
    ".\u{1F9D2}",
];

fn frontmatter_message(err: &FrontmatterError) -> String {
    match err {
        FrontmatterError::MissingFrontmatter => MISSING_FRONTMATTER.to_string(),
        FrontmatterError::InvalidYaml(inner) => format!("invalid YAML frontmatter: {inner}"),
        FrontmatterError::EmptyModule => EMPTY_MODULE.to_string(),
        FrontmatterError::InvalidTestField { field, .. } => format!("{field} must be a mapping"),
    }
}

fn default_prompt_aliases() -> Vec<String> {
    CURATED_PROMPT_ALIASES
        .iter()
        .map(|alias| alias.to_string())
        .collect()
}

fn declared_prompt_aliases(raw: &str) -> Option<Vec<String>> {
    let after_key = raw.split_once(PROMPT_ALIASES_KEY)?.1;
    let open = after_key.find('[')?;
    let close = after_key.find(']')?;
    if close < open {
        return None;
    }
    let mut aliases = Vec::new();
    let mut rest = &after_key[open + 1..close];
    while let Some((_, tail)) = rest.split_once('"') {
        let (alias, tail) = tail.split_once('"')?;
        aliases.push(alias.to_string());
        rest = tail;
    }
    Some(aliases)
}

fn load_prompt_aliases(lock_path: &Path) -> Vec<String> {
    match std::fs::read_to_string(lock_path) {
        Ok(raw) => declared_prompt_aliases(&raw).unwrap_or_else(default_prompt_aliases),
        Err(_) => default_prompt_aliases(),
    }
}

fn module_observer<'a>(
    observe: &'a dyn Fn(&str, &str) -> Result<Option<String>, String>,
    module: &'a str,
) -> impl Fn(&str) -> Result<Option<String>, String> + 'a {
    move |target| observe(module, target)
}

fn status(
    root: &Path,
    observe: &dyn Fn(&str, &str) -> Result<Option<String>, String>,
    heal: &dyn Fn() -> Result<u64, String>,
    recover: &dyn Fn() -> Result<(), String>,
    out: &mut dyn FnMut(&str),
) -> Result<i32, String> {
    let paths = resolve_paths(root);
    let provider = DiskProvider::open(&paths.store_root);

    recover()?;
    heal()?;

    let aliases = load_prompt_aliases(&paths.lock_path);
    let files = find_prompt_files(root, &aliases).map_err(|err| err.to_string())?;

    let pairs: Vec<(String, String)> = files
        .iter()
        .filter_map(|path| {
            let raw = std::fs::read_to_string(path).ok()?;
            Some((raw, rel_to(root, path)))
        })
        .collect();
    if let Some(message) = find_duplicate_module(&pairs) {
        return Err(message);
    }

    let mut has_error = false;
    for path in &files {
        let rel = rel_to(root, path);
        let raw = std::fs::read_to_string(path).map_err(|err| err.to_string())?;
        let parsed = parse_frontmatter(&raw).map_err(|err| frontmatter_message(&err))?;
        let module = parsed.frontmatter.module;
        let entry = classify_at_head(
            &provider,
            root,
            &rel,
            &module,
            &parsed.frontmatter.targets,
            &module_observer(observe, &module),
        )?;
        if entry.is_error() {
            has_error = true;
        }
        out(&entry.line());
    }

    Ok(has_error as i32)
}

/// Run `napl status` against `root`, printing each status line to standard output.
///
/// `recover` runs the store's startup recovery pass, `heal` records a `move`
/// event per relocated generated tree and returns the count of modules healed,
/// and `observe` answers, for one module and one of its targets, the store tree
/// name of that target's current on-disk generated tree. Every capability that
/// a read handle cannot reach is injected: this module never reads a clock,
/// probes a process, or writes the store itself. The exit code is `1` when any
/// prompt is in a drift or unattributed state and `0` otherwise.
pub fn run(
    root: &Path,
    observe: &dyn Fn(&str, &str) -> Result<Option<String>, String>,
    heal: &dyn Fn() -> Result<u64, String>,
    recover: &dyn Fn() -> Result<(), String>,
) -> Result<i32, String> {
    status(root, observe, heal, recover, &mut |line| println!("{line}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn temp_root(label: &str) -> PathBuf {
        let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "napl-cmd-status-io-{}-{}-{}",
            std::process::id(),
            label,
            unique
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp root");
        dir
    }

    fn write_file(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(&path, content).expect("write");
    }

    fn prompt(module: &str) -> String {
        format!("---\nmodule: {module}\ntargets: [rust]\n---\n\nsay hello\n")
    }

    fn capture(root: &Path) -> (Result<i32, String>, Vec<String>) {
        let mut lines = Vec::new();
        let code = status(root, &|_, _| Ok(None), &|| Ok(0), &|| Ok(()), &mut |line| {
            lines.push(line.to_string())
        });
        (code, lines)
    }

    #[test]
    fn an_empty_project_prints_nothing_and_exits_zero() {
        let root = temp_root("empty");
        let (code, lines) = capture(&root);
        assert_eq!(code, Ok(0));
        assert!(lines.is_empty());
    }

    #[test]
    fn an_ungenerated_prompt_is_prompt_stale_and_still_exits_zero() {
        let root = temp_root("stale");
        write_file(&root, "demo.napl", &prompt("demo"));
        let (code, lines) = capture(&root);
        assert_eq!(code, Ok(0));
        assert_eq!(lines, vec!["prompt-stale demo.napl (never generated)"]);
    }

    #[test]
    fn prompts_print_in_discovery_order() {
        let root = temp_root("order");
        write_file(&root, "b.napl", &prompt("bee"));
        write_file(&root, "a.napl", &prompt("ay"));
        let (code, lines) = capture(&root);
        assert_eq!(code, Ok(0));
        assert_eq!(
            lines,
            vec![
                "prompt-stale a.napl (never generated)",
                "prompt-stale b.napl (never generated)",
            ]
        );
    }

    #[test]
    fn a_duplicate_module_is_an_error_before_any_line_prints() {
        let root = temp_root("dup");
        write_file(&root, "a.napl", &prompt("demo"));
        write_file(&root, "b.napl", &prompt("demo"));
        let (code, lines) = capture(&root);
        assert_eq!(
            code,
            find_duplicate_module(&[
                (prompt("demo"), "a.napl".to_string()),
                (prompt("demo"), "b.napl".to_string()),
            ])
            .map(Err)
            .expect("duplicate detected")
        );
        assert!(lines.is_empty());
    }

    #[test]
    fn a_prompt_without_frontmatter_reports_the_pinned_message() {
        let root = temp_root("nofm");
        write_file(&root, "demo.napl", "say hello\n");
        let (code, _) = capture(&root);
        assert_eq!(code, Err(MISSING_FRONTMATTER.to_string()));
    }

    #[test]
    fn an_empty_module_reports_the_pinned_message() {
        let root = temp_root("emptymod");
        write_file(&root, "demo.napl", "---\nmodule: \"\"\n---\n\nsay hello\n");
        let (code, _) = capture(&root);
        assert_eq!(code, Err(EMPTY_MODULE.to_string()));
    }

    #[test]
    fn invalid_yaml_frontmatter_is_prefixed_with_its_own_wording() {
        let root = temp_root("badyaml");
        write_file(&root, "demo.napl", "---\nmodule: [unclosed\n---\n\nsay hi\n");
        let message = capture(&root).0.expect_err("invalid yaml");
        assert!(
            message.starts_with("invalid YAML frontmatter: "),
            "unexpected message: {message}"
        );
    }

    #[test]
    fn recovery_runs_before_healing_and_classification() {
        let root = temp_root("order-of-steps");
        write_file(&root, "demo.napl", &prompt("demo"));
        let log: Mutex<Vec<String>> = Mutex::new(Vec::new());
        let code = status(
            &root,
            &|_, _| Ok(None),
            &|| {
                log.lock().expect("log").push("heal".to_string());
                Ok(0)
            },
            &|| {
                log.lock().expect("log").push("recover".to_string());
                Ok(())
            },
            &mut |_| log.lock().expect("log").push("classify".to_string()),
        );
        assert_eq!(code, Ok(0));
        assert_eq!(
            log.into_inner().expect("log"),
            vec![
                "recover".to_string(),
                "heal".to_string(),
                "classify".to_string()
            ]
        );
    }

    #[test]
    fn a_recovery_failure_short_circuits() {
        let root = temp_root("recover-fails");
        write_file(&root, "demo.napl", &prompt("demo"));
        let healed = Mutex::new(false);
        let classified = Mutex::new(false);
        let code = status(
            &root,
            &|_, _| Ok(None),
            &|| {
                *healed.lock().expect("healed") = true;
                Ok(0)
            },
            &|| Err("recovery refused".to_string()),
            &mut |_| *classified.lock().expect("classified") = true,
        );
        assert_eq!(code, Err("recovery refused".to_string()));
        assert!(!*healed.lock().expect("healed"));
        assert!(!*classified.lock().expect("classified"));
    }

    #[test]
    fn a_healing_failure_short_circuits() {
        let root = temp_root("heal-fails");
        write_file(&root, "demo.napl", &prompt("demo"));
        let classified = Mutex::new(false);
        let code = status(
            &root,
            &|_, _| Ok(None),
            &|| Err("ambiguous move".to_string()),
            &|| Ok(()),
            &mut |_| *classified.lock().expect("classified") = true,
        );
        assert_eq!(code, Err("ambiguous move".to_string()));
        assert!(!*classified.lock().expect("classified"));
    }

    #[test]
    fn the_module_observer_forwards_its_module_with_each_target() {
        let seen: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
        let observe = |module: &str, target: &str| {
            seen.lock()
                .expect("seen")
                .push((module.to_string(), target.to_string()));
            Ok(Some("tree".to_string()))
        };
        {
            let for_module = module_observer(&observe, "demo");
            assert_eq!(for_module("rust"), Ok(Some("tree".to_string())));
            assert_eq!(for_module("typescript"), Ok(Some("tree".to_string())));
        }
        assert_eq!(
            seen.lock().expect("seen").clone(),
            vec![
                ("demo".to_string(), "rust".to_string()),
                ("demo".to_string(), "typescript".to_string()),
            ]
        );
    }

    #[test]
    fn declared_prompt_aliases_override_the_curated_defaults() {
        let root = temp_root("aliases");
        write_file(
            &root,
            ".napl/lock.json",
            "{\n  \"model\": \"m\",\n  \"promptAliases\": [\".\u{1F9D1}\", \".\u{1F464}\"]\n}\n",
        );
        let aliases = load_prompt_aliases(&resolve_paths(&root).lock_path);
        assert_eq!(aliases, vec![".\u{1F9D1}".to_string(), ".\u{1F464}".to_string()]);
    }

    #[test]
    fn an_absent_lock_falls_back_to_the_curated_aliases() {
        let root = temp_root("no-lock");
        let aliases = load_prompt_aliases(&resolve_paths(&root).lock_path);
        assert_eq!(aliases, default_prompt_aliases());
    }

    #[test]
    fn an_emoji_alias_prompt_is_discovered_and_classified() {
        let root = temp_root("emoji");
        write_file(&root, "demo.\u{1F9D1}", &prompt("demo"));
        let (code, lines) = capture(&root);
        assert_eq!(code, Ok(0));
        assert_eq!(lines, vec!["prompt-stale demo.\u{1F9D1} (never generated)"]);
    }
}
