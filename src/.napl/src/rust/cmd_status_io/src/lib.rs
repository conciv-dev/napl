//! The `napl status` command.
//!
//! The I/O shell for `napl status`: it heals moved generated files, discovers
//! every prompt in the project, rejects duplicate module declarations, and
//! prints one status line per prompt. The exit code is `1` when any prompt is
//! in a drift or unattributed state and `0` otherwise. Every path reads or
//! writes the real filesystem, so this module declares no given/expect corpus;
//! its behavior is pinned by the conformance suite's status scenarios.

use std::path::Path;

use discovery_core::find_duplicate_module;
use healing_io::heal_moved_files;
use paths_core::{rel_to, resolve_paths};
use paths_walk::find_prompt_files;
use schemas_frontmatter::{parse_frontmatter, FrontmatterError};
use state_io::{load_prompt_aliases, read_journal, read_map, write_map};
use statusclass_io::classify;

/// The message for a prompt file with no frontmatter block at all.
const MISSING_FRONTMATTER: &str =
    "missing YAML frontmatter: a prompt file must start with a --- delimited block";

/// The message for a prompt whose `module` field is present but empty.
const EMPTY_MODULE: &str = "module must not be empty";

/// Render a frontmatter failure as the exact message the CLI surfaces.
///
/// `FrontmatterError`'s own `Display` rewords these, so it is deliberately not
/// used here: these strings are the pinned observable contract.
fn frontmatter_message(err: &FrontmatterError) -> String {
    match err {
        FrontmatterError::MissingFrontmatter => MISSING_FRONTMATTER.to_string(),
        FrontmatterError::InvalidYaml(inner) => format!("invalid YAML frontmatter: {inner}"),
        FrontmatterError::EmptyModule => EMPTY_MODULE.to_string(),
        FrontmatterError::InvalidTestField { field, .. } => format!("{field} must be a mapping"),
    }
}

/// Run status classification across all prompts, emitting each line through `out`.
fn status(root: &Path, now: &dyn Fn() -> String, out: &mut dyn FnMut(&str)) -> Result<i32, String> {
    let paths = resolve_paths(root);
    let mut map = read_map(&paths.map_path)?;
    let (journal, _warnings) = read_journal(&paths.journal_path)?;

    let heals = heal_moved_files(root, &paths, &mut map, &journal, now)?;
    if !heals.is_empty() {
        write_map(&paths.map_path, &map)?;
    }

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
        let entry = classify(
            root,
            &rel,
            &raw,
            &parsed.frontmatter.module,
            &parsed.frontmatter.targets,
            &map,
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
/// `now` is the timestamp source forwarded into the heal step; this module
/// never reads the wall clock itself.
pub fn run(root: &Path, now: &dyn Fn() -> String) -> Result<i32, String> {
    status(root, now, &mut |line| println!("{line}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use schemas_map::{map_to_json, parse_map, NaplMap};
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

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

    fn now() -> String {
        "2024-01-01T00:00:00.000Z".to_string()
    }

    fn capture(root: &Path) -> (Result<i32, String>, Vec<String>) {
        let mut lines = Vec::new();
        let code = status(root, &now, &mut |line| lines.push(line.to_string()));
        (code, lines)
    }

    /// A map recording one rust module generated into one file with `hash`.
    fn map_with(module: &str, prompt_hash: &str, file: &str, hash: &str) -> NaplMap {
        let raw = format!(
            r#"{{
              "version": 2,
              "prompts": {{
                "{module}": {{
                  "module": "{module}",
                  "promptHash": "{prompt_hash}",
                  "declaredTargets": ["rust"],
                  "targets": {{
                    "rust": {{
                      "promptHashAtGen": "{prompt_hash}",
                      "files": ["{file}"]
                    }}
                  }}
                }}
              }},
              "files": {{
                "{file}": {{
                  "target": "rust",
                  "hash": "{hash}",
                  "prompts": ["{module}"]
                }}
              }}
            }}"#
        );
        parse_map(&raw).expect("map fixture parses")
    }

    fn write_map_file(root: &Path, map: &NaplMap) {
        let path = resolve_paths(root).map_path;
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(&path, map_to_json(map)).expect("write map");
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
    fn a_missing_generated_file_is_drift_and_exits_one() {
        let root = temp_root("drift");
        let raw = prompt("demo");
        write_file(&root, "demo.napl", &raw);
        let rel = ".napl/src/rust/demo/src/lib.rs";
        write_map_file(
            &root,
            &map_with("demo", &hash::content_hash(&raw), rel, "deadbeef"),
        );
        let (code, lines) = capture(&root);
        assert_eq!(code, Ok(1));
        assert_eq!(lines.len(), 1);
        assert!(lines[0].starts_with("DRIFT        demo.napl"));
        assert!(lines[0].contains("is missing"));
    }

    #[test]
    fn an_edited_generated_file_is_drift() {
        let root = temp_root("edited");
        let raw = prompt("demo");
        write_file(&root, "demo.napl", &raw);
        let rel = ".napl/src/rust/demo/src/lib.rs";
        write_file(&root, rel, "fn main() {}\n");
        write_map_file(
            &root,
            &map_with("demo", &hash::content_hash(&raw), rel, "not-the-hash"),
        );
        let (code, lines) = capture(&root);
        assert_eq!(code, Ok(1));
        assert!(lines[0].contains("was edited"));
    }

    #[test]
    fn a_generated_prompt_whose_files_match_is_clean() {
        let root = temp_root("clean");
        let raw = prompt("demo");
        write_file(&root, "demo.napl", &raw);
        let rel = ".napl/src/rust/demo/src/lib.rs";
        let body = "fn main() {}\n";
        write_file(&root, rel, body);
        write_map_file(
            &root,
            &map_with(
                "demo",
                &hash::content_hash(&raw),
                rel,
                &hash::content_hash(body),
            ),
        );
        let (code, lines) = capture(&root);
        assert_eq!(code, Ok(0));
        assert_eq!(lines, vec!["clean        demo.napl"]);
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
    fn a_moved_generated_file_heals_and_rewrites_the_map() {
        let root = temp_root("heal");
        let raw = prompt("demo");
        write_file(&root, "demo.napl", &raw);
        let old_rel = ".napl/src/rust/demo/src/lib.rs";
        let new_rel = ".napl/src/rust/moved/src/lib.rs";
        let body = "fn main() {}\n";
        write_file(&root, new_rel, body);
        write_map_file(
            &root,
            &map_with(
                "demo",
                &hash::content_hash(&raw),
                old_rel,
                &hash::content_hash(body),
            ),
        );

        let (code, lines) = capture(&root);
        assert_eq!(code, Ok(0));
        assert_eq!(lines, vec!["clean        demo.napl"]);

        let healed = read_map(&resolve_paths(&root).map_path).expect("map");
        assert!(healed.files.get(new_rel).is_some());
        assert!(healed.files.get(old_rel).is_none());
    }

    #[test]
    fn no_heals_leaves_the_map_unwritten() {
        let root = temp_root("nowrite");
        write_file(&root, "demo.napl", &prompt("demo"));
        let map_path = resolve_paths(&root).map_path;
        assert!(!map_path.exists());
        assert_eq!(capture(&root).0, Ok(0));
        assert!(
            !map_path.exists(),
            "status must not write the map when nothing healed"
        );
    }
}
