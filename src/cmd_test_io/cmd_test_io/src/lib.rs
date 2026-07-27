//! The `napl test [target]` command.
//!
//! Runs a target's test command without regenerating anything: it resolves the
//! target adapter, ensures the target's source directory exists, prints the
//! command it is about to run, spawns it, prints its output, and passes through
//! its exit code. Every function touches the real filesystem or a subprocess,
//! so this is an I/O shell, not a pure module.

use std::fs;
use std::path::Path;

use paths_core::resolve_paths;
use process_run::run_command;
use targets::{get_adapter, TestRunCommand};

/// The single line printed before the command is spawned.
fn announcement(test: &TestRunCommand, dir: &str) -> String {
    format!(
        "running {} {} (in {})",
        test.command,
        test.args.join(" "),
        dir
    )
}

/// Run `target`'s test command under `root`, streaming its output and passing
/// through its exit code. The `Err` string is the bare error message: the
/// resolver's own message for an unknown target, or the I/O error's display for
/// a directory-creation failure.
pub fn run(root: &Path, target: &str) -> Result<i32, String> {
    let adapter = get_adapter(target)?;
    let paths = resolve_paths(root);
    let target_dir = paths.src_dir.join(target);
    fs::create_dir_all(&target_dir).map_err(|error| error.to_string())?;

    let dir = target_dir.to_string_lossy();
    let test = adapter.test_command(&dir);
    println!("{}", announcement(&test, &dir));

    let result = run_command(&test.command, &test.args, &target_dir);
    if !result.output.trim().is_empty() {
        println!("{}", result.output.trim_end());
    }
    Ok(result.code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn temp_root(label: &str) -> std::path::PathBuf {
        let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "napl-cmd-test-io-{}-{}-{}",
            std::process::id(),
            label,
            unique
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp root");
        dir
    }

    #[test]
    fn unknown_target_returns_the_resolvers_message() {
        let root = temp_root("unknown");
        let error = run(&root, "cobol").expect_err("unknown target");
        assert_eq!(error, get_adapter("cobol").expect_err("resolver message"));
        assert!(!root.join(".napl/src/cobol").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_directory_creation_failure_returns_the_io_error_display() {
        let root = temp_root("blocked");
        fs::create_dir_all(root.join(".napl")).expect("napl dir");
        // A file where the source directory belongs: `create_dir_all` fails.
        fs::write(root.join(".napl/src"), "not a directory").expect("blocker");
        let error = run(&root, "rust").expect_err("io failure");
        let expected = fs::create_dir_all(root.join(".napl/src/rust"))
            .expect_err("io failure")
            .to_string();
        assert_eq!(error, expected);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_target_directory_is_created_and_the_exit_code_passes_through() {
        let root = temp_root("run");
        // `cargo test` in an empty directory finds no manifest and fails.
        let code = run(&root, "rust").expect("ran");
        assert!(root.join(".napl/src/rust").is_dir());
        assert_ne!(code, 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_announcement_joins_the_arguments_with_one_space() {
        let test = get_adapter("rust").expect("rust adapter").test_command("/w");
        assert_eq!(announcement(&test, "/w"), "running cargo test (in /w)");

        let multi = TestRunCommand {
            command: "npx".to_string(),
            args: vec!["vitest".to_string(), "run".to_string()],
        };
        assert_eq!(
            announcement(&multi, "/w/ts"),
            "running npx vitest run (in /w/ts)"
        );

        let bare = TestRunCommand {
            command: "make".to_string(),
            args: Vec::new(),
        };
        assert_eq!(announcement(&bare, "/w"), "running make  (in /w)");
    }
}
