//! The `napl init` command.
//!
//! Scaffolds the `.napl` layout: the base directories, the lock and the empty
//! map, the guard documents in every starter target directory, the example
//! prompt, the Claude deny rules, and the pre-commit hook. Every function
//! touches the real filesystem, so this is an I/O shell, not a pure module.

use std::fs;
use std::path::{Path, PathBuf};

use fsutil_io::{exists, read_opt, set_mode, write, EXEC_MODE};
use guard::{
    claude_settings_snippet, merge_claude_settings, SettingsMergeAction, GUARD_DOC,
    GUARD_FILE_NAMES, PRE_COMMIT_HOOK, PRE_COMMIT_HOOK_LINE,
};
use paths_core::resolve_paths;
use schemas_lock::DEFAULT_MODEL;
use schemas_map::empty_map;
use state_io::{default_lock, write_lock, write_map};
use targets::starter_targets;

/// The starter prompt `init` writes into the examples directory.
const EXAMPLE_PROMPT: &str = "---\nmodule: greeting\ndeps: []\ntargets: [typescript]\ntests:\n  - name: greets by name\n    given: { name: World }\n    expect: { message: \"Hello, World!\" }\n  - name: trims surrounding whitespace\n    given: { name: \"  Ada  \" }\n    expect: { message: \"Hello, Ada!\" }\n---\n# Greeting\n\nExpose a `greet` function that takes a person's name and returns a friendly\ngreeting message.\n\n- The greeting has the form `Hello, <name>!`.\n- Leading and trailing whitespace in the name is trimmed before use.\n- An empty or whitespace-only name is rejected with an error.\n";

/// A path as it is printed: its lossy rendering, owned.
fn display(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

/// Write `contents` to `path` only when it is missing, reporting which happened.
fn write_if_absent(path: &Path, contents: &str, emit: &mut dyn FnMut(&str)) -> Result<(), String> {
    if exists(path) {
        emit(&format!("exists  {}", display(path)));
        return Ok(());
    }
    write(path, contents).map_err(|error| error.to_string())?;
    emit(&format!("create  {}", display(path)));
    Ok(())
}

/// The git directory for `root`: the first `.git` directory found walking up.
fn find_git_dir(root: &Path) -> Option<PathBuf> {
    let mut current = root.to_path_buf();
    loop {
        let candidate = current.join(".git");
        if candidate.is_dir() {
            return Some(candidate);
        }
        match current.parent() {
            None => return None,
            Some(parent) if parent == current => return None,
            Some(parent) => current = parent.to_path_buf(),
        }
    }
}

/// Merge the NAPL deny rules into `root`'s Claude settings.
fn install_claude_settings(root: &Path, emit: &mut dyn FnMut(&str)) -> Result<(), String> {
    let settings_path = root.join(".claude").join("settings.json");
    let existing = read_opt(&settings_path).map_err(|error| error.to_string())?;
    let merged = merge_claude_settings(existing.as_deref());
    let path = display(&settings_path);
    match merged.action {
        SettingsMergeAction::Create => {
            if let Some(content) = merged.content {
                fs::create_dir_all(root.join(".claude")).map_err(|error| error.to_string())?;
                write(&settings_path, &content).map_err(|error| error.to_string())?;
                emit(&format!("create  {} (deny Edit on .napl/src/**)", path));
            }
        }
        SettingsMergeAction::Update => {
            if let Some(content) = merged.content {
                write(&settings_path, &content).map_err(|error| error.to_string())?;
                emit(&format!(
                    "update  {} (added deny rule for .napl/src/**)",
                    path
                ));
            }
        }
        SettingsMergeAction::Unchanged => {
            emit(&format!(
                "exists  {} already denies edits to .napl/src/**",
                path
            ));
        }
        SettingsMergeAction::Manual => {
            emit(&format!(
                "note: {} exists but could not be safely merged — add this to it yourself:",
                path
            ));
            emit(&claude_settings_snippet());
        }
    }
    Ok(())
}

/// Install the drift-gating pre-commit hook, if this tree is a git repository.
fn install_pre_commit_hook(root: &Path, emit: &mut dyn FnMut(&str)) -> Result<(), String> {
    let git_dir = match find_git_dir(root) {
        None => {
            emit("note: no .git directory found — skipping pre-commit hook install (run napl init again after git init)");
            return Ok(());
        }
        Some(git_dir) => git_dir,
    };

    let hooks_dir = git_dir.join("hooks");
    let hook_path = hooks_dir.join("pre-commit");
    if exists(&hook_path) {
        emit(&format!(
            "exists  {} — leaving it untouched; add \"{}\" to it to gate commits on drift",
            display(&hook_path),
            PRE_COMMIT_HOOK_LINE
        ));
        return Ok(());
    }

    fs::create_dir_all(&hooks_dir).map_err(|error| error.to_string())?;
    write(&hook_path, PRE_COMMIT_HOOK).map_err(|error| error.to_string())?;
    set_mode(&hook_path, EXEC_MODE).map_err(|error| error.to_string())?;
    emit(&format!(
        "create  {} (runs napl status; blocks commits on drift)",
        display(&hook_path)
    ));
    Ok(())
}

/// Scaffold the project under `root`, reporting each line to `emit` in order.
fn scaffold(root: &Path, emit: &mut dyn FnMut(&str)) -> Result<i32, String> {
    let paths = resolve_paths(root);

    fs::create_dir_all(&paths.ir_dir).map_err(|error| error.to_string())?;
    fs::create_dir_all(&paths.src_dir).map_err(|error| error.to_string())?;
    fs::create_dir_all(&paths.examples_dir).map_err(|error| error.to_string())?;

    if exists(&paths.lock_path) {
        emit(&format!("exists  {}", display(&paths.lock_path)));
    } else {
        write_lock(&paths.lock_path, &default_lock())?;
        emit(&format!(
            "create  {} (model: {}, backend: claude-cli)",
            display(&paths.lock_path),
            DEFAULT_MODEL
        ));
    }

    if exists(&paths.map_path) {
        emit(&format!("exists  {}", display(&paths.map_path)));
    } else {
        write_map(&paths.map_path, &empty_map())?;
        emit(&format!("create  {}", display(&paths.map_path)));
    }

    for target in starter_targets() {
        let target_dir = paths.src_dir.join(target);
        fs::create_dir_all(&target_dir).map_err(|error| error.to_string())?;
        for name in GUARD_FILE_NAMES {
            write_if_absent(&target_dir.join(name), GUARD_DOC, emit)?;
        }
    }

    write_if_absent(
        &paths.examples_dir.join("greeting.napl"),
        EXAMPLE_PROMPT,
        emit,
    )?;

    install_claude_settings(root, emit)?;
    install_pre_commit_hook(root, emit)?;

    emit("initialized. Next: edit a *.napl prompt, then run \"napl gen <target>\" (e.g. napl gen typescript).");
    emit("gen runs a coding agent that writes the source directly, then derives the IR and attribution.");
    Ok(0)
}

/// Scaffold the `.napl` project layout under `root`. The `Err` string is the
/// bare error message: an I/O error's display, or the string the lock or map
/// writer returns.
pub fn run(root: &Path) -> Result<i32, String> {
    scaffold(root, &mut |line| println!("{}", line))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn temp_root(label: &str) -> PathBuf {
        let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "napl-cmd-init-io-{}-{}-{}",
            std::process::id(),
            label,
            unique
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp root");
        dir
    }

    /// Run the scaffolder against `root`, collecting the lines it emits.
    fn init(root: &Path) -> (Result<i32, String>, Vec<String>) {
        let mut lines = Vec::new();
        let code = scaffold(root, &mut |line| lines.push(line.to_string()));
        (code, lines)
    }

    #[test]
    fn a_fresh_root_is_scaffolded_and_returns_zero() {
        let root = temp_root("fresh");
        let (code, lines) = init(&root);
        assert_eq!(code, Ok(0));

        assert!(root.join(".napl/ir").is_dir());
        assert!(root.join(".napl/src").is_dir());
        assert!(root.join("examples").is_dir());
        assert!(root.join(".napl/lock.json").is_file());
        assert!(root.join(".napl/map.json").is_file());
        for target in starter_targets() {
            for name in GUARD_FILE_NAMES {
                let path = root.join(".napl/src").join(target).join(name);
                assert_eq!(fs::read_to_string(&path).expect("guard doc"), GUARD_DOC);
            }
        }
        assert_eq!(
            fs::read_to_string(root.join("examples/greeting.napl")).expect("example"),
            EXAMPLE_PROMPT
        );
        assert_eq!(
            fs::read_to_string(root.join(".claude/settings.json")).expect("settings"),
            claude_settings_snippet()
        );

        assert_eq!(
            lines[0],
            format!(
                "create  {} (model: {}, backend: claude-cli)",
                display(&root.join(".napl/lock.json")),
                DEFAULT_MODEL
            )
        );
        assert_eq!(
            lines[1],
            format!("create  {}", display(&root.join(".napl/map.json")))
        );
        assert_eq!(
            lines[2],
            format!(
                "create  {}",
                display(&root.join(".napl/src/typescript/AGENTS.md"))
            )
        );
        assert_eq!(
            lines[3],
            format!(
                "create  {}",
                display(&root.join(".napl/src/typescript/CLAUDE.md"))
            )
        );
        assert_eq!(
            lines[4],
            format!(
                "create  {}",
                display(&root.join(".napl/src/react/AGENTS.md"))
            )
        );
        assert_eq!(
            lines[5],
            format!(
                "create  {}",
                display(&root.join(".napl/src/react/CLAUDE.md"))
            )
        );
        assert_eq!(
            lines[6],
            format!("create  {}", display(&root.join("examples/greeting.napl")))
        );
        assert_eq!(
            lines[7],
            format!(
                "create  {} (deny Edit on .napl/src/**)",
                display(&root.join(".claude/settings.json"))
            )
        );
        assert_eq!(
            lines[lines.len() - 2],
            "initialized. Next: edit a *.napl prompt, then run \"napl gen <target>\" (e.g. napl gen typescript)."
        );
        assert_eq!(
            lines[lines.len() - 1],
            "gen runs a coding agent that writes the source directly, then derives the IR and attribution."
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_second_run_reports_every_file_as_existing_and_rewrites_nothing() {
        let root = temp_root("idempotent");
        let (first, _) = init(&root);
        assert_eq!(first, Ok(0));
        fs::write(root.join(".napl/src/react/AGENTS.md"), "edited").expect("edit");

        let (code, lines) = init(&root);
        assert_eq!(code, Ok(0));
        assert_eq!(
            fs::read_to_string(root.join(".napl/src/react/AGENTS.md")).expect("guard doc"),
            "edited"
        );
        assert_eq!(
            lines[0],
            format!("exists  {}", display(&root.join(".napl/lock.json")))
        );
        assert_eq!(
            lines[1],
            format!("exists  {}", display(&root.join(".napl/map.json")))
        );
        assert_eq!(
            lines[6],
            format!("exists  {}", display(&root.join("examples/greeting.napl")))
        );
        assert_eq!(
            lines[7],
            format!(
                "exists  {} already denies edits to .napl/src/**",
                display(&root.join(".claude/settings.json"))
            )
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn existing_settings_without_the_rule_are_updated_in_place() {
        let root = temp_root("settings-update");
        fs::create_dir_all(root.join(".claude")).expect("claude dir");
        fs::write(
            root.join(".claude/settings.json"),
            "{\n  \"permissions\": {\n    \"deny\": []\n  }\n}\n",
        )
        .expect("settings");

        let (code, lines) = init(&root);
        assert_eq!(code, Ok(0));
        let settings = fs::read_to_string(root.join(".claude/settings.json")).expect("settings");
        assert!(settings.contains("Edit(/.napl/src/**)"));
        assert!(lines.contains(&format!(
            "update  {} (added deny rule for .napl/src/**)",
            display(&root.join(".claude/settings.json"))
        )));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn unmergeable_settings_print_the_note_and_the_snippet() {
        let root = temp_root("settings-manual");
        fs::create_dir_all(root.join(".claude")).expect("claude dir");
        fs::write(root.join(".claude/settings.json"), "not json at all").expect("settings");

        let (code, lines) = init(&root);
        assert_eq!(code, Ok(0));
        assert_eq!(
            fs::read_to_string(root.join(".claude/settings.json")).expect("settings"),
            "not json at all"
        );
        let note = format!(
            "note: {} exists but could not be safely merged — add this to it yourself:",
            display(&root.join(".claude/settings.json"))
        );
        let index = lines.iter().position(|line| line == &note).expect("note");
        assert_eq!(lines[index + 1], claude_settings_snippet());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_hook_is_installed_executable_when_a_git_directory_is_found() {
        let root = temp_root("hook");
        fs::create_dir_all(root.join(".git")).expect("git dir");

        let (code, lines) = init(&root);
        assert_eq!(code, Ok(0));
        let hook_path = root.join(".git/hooks/pre-commit");
        assert_eq!(
            fs::read_to_string(&hook_path).expect("hook"),
            PRE_COMMIT_HOOK
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&hook_path)
                .expect("hook metadata")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, EXEC_MODE);
        }
        assert!(lines.contains(&format!(
            "create  {} (runs napl status; blocks commits on drift)",
            display(&hook_path)
        )));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_existing_hook_is_left_untouched() {
        let root = temp_root("hook-exists");
        fs::create_dir_all(root.join(".git/hooks")).expect("hooks dir");
        fs::write(root.join(".git/hooks/pre-commit"), "#!/bin/sh\nexit 0\n").expect("hook");

        let (code, lines) = init(&root);
        assert_eq!(code, Ok(0));
        assert_eq!(
            fs::read_to_string(root.join(".git/hooks/pre-commit")).expect("hook"),
            "#!/bin/sh\nexit 0\n"
        );
        assert!(lines.contains(&format!(
            "exists  {} — leaving it untouched; add \"{}\" to it to gate commits on drift",
            display(&root.join(".git/hooks/pre-commit")),
            PRE_COMMIT_HOOK_LINE
        )));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_git_directory_is_found_by_walking_up_from_the_root() {
        let root = temp_root("hook-parent");
        fs::create_dir_all(root.join(".git")).expect("git dir");
        let nested = root.join("packages/app");
        fs::create_dir_all(&nested).expect("nested root");

        let (code, _) = init(&nested);
        assert_eq!(code, Ok(0));
        assert_eq!(
            fs::read_to_string(root.join(".git/hooks/pre-commit")).expect("hook"),
            PRE_COMMIT_HOOK
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_dot_git_that_is_a_file_is_not_a_git_directory() {
        let root = temp_root("git-file");
        fs::write(root.join(".git"), "gitdir: elsewhere\n").expect("git file");
        assert_ne!(find_git_dir(&root), Some(root.join(".git")));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_missing_git_directory_prints_the_skip_note() {
        let root = temp_root("no-git");
        let git_dir = find_git_dir(&root);
        let (code, lines) = init(&root);
        assert_eq!(code, Ok(0));
        if git_dir.is_none() {
            assert!(lines.contains(
                &"note: no .git directory found — skipping pre-commit hook install (run napl init again after git init)".to_string()
            ));
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_io_failure_is_returned_as_the_errors_display() {
        let root = temp_root("blocked");
        fs::write(root.join(".napl"), "not a directory").expect("blocker");

        let (code, lines) = init(&root);
        let expected = fs::create_dir_all(root.join(".napl/ir"))
            .expect_err("io failure")
            .to_string();
        assert_eq!(code, Err(expected));
        assert!(lines.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_example_prompt_uses_two_space_yaml_indentation_and_ends_with_a_newline() {
        assert!(EXAMPLE_PROMPT.ends_with('\n'));
        assert!(!EXAMPLE_PROMPT.contains('\t'));
        assert!(EXAMPLE_PROMPT.starts_with("---\nmodule: greeting\n"));
        assert!(EXAMPLE_PROMPT.contains("\n  - name: greets by name\n"));
    }
}
