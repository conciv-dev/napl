//! The command line contract, end to end against the real binary.
//!
//! Help and strict parsing are the dispatch loop's, ahead of every command, so
//! these tests drive the shipped executable rather than the library: only the
//! process boundary proves that a usage error reaches stderr, that stdout stays
//! empty, and that the pinned exit code 2 leaves the shell.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

use common::{scratch, write, Scratch};

const BIN: &str = env!("CARGO_BIN_EXE_napl");

/// Run the real binary in a directory and capture everything it says.
fn run(cwd: &Path, args: &[&str]) -> (i32, String, String) {
    let mut command = Command::new(BIN);
    command.current_dir(cwd);
    for arg in args {
        command.arg(arg);
    }
    let out = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("the napl binary runs");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("expected canonical JSON, got {text:?}: {e}"))
}

/// Every entry the directory holds, recursively, as sorted relative paths, so a
/// "mutated nothing" claim is checked rather than asserted.
fn footprint(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    collect(dir, dir, &mut out);
    out.sort();
    out
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let rel = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
        out.push(rel);
        if path.is_dir() {
            collect(root, &path, out);
        }
    }
}

fn empty_dir(label: &str) -> (Scratch, PathBuf) {
    let scratch = scratch(label);
    let dir = scratch.root.join("dir");
    std::fs::create_dir_all(&dir).unwrap();
    (scratch, dir)
}

// ------------------------------------------------------------------ help

/// `napl init --help` used to initialize the workspace, because init parsed its
/// own arguments and never looked for a help flag. Help is the dispatch loop's
/// now, answered ahead of the command, and it is a pure read.
#[test]
fn init_help_prints_usage_and_creates_nothing() {
    let (_scratch, dir) = empty_dir("help-init");
    let before = footprint(&dir);

    let (code, out, err) = run(&dir, &["init", "--help"]);
    assert_eq!(code, 0, "{err}");
    let payload = json(&out);
    assert_eq!(payload["command"], "init");
    assert_eq!(payload["usage"], "napl init");
    assert!(payload["summary"].as_str().unwrap().len() > 10);
    assert_eq!(
        payload["flags"].as_array().unwrap().len(),
        0,
        "init accepts no flags beyond the shared help flag"
    );
    assert_eq!(footprint(&dir), before, "init --help created nothing");
    assert!(!dir.join(".napl").exists(), "no records directory appeared");
}

/// `napl watch --help` used to start the watcher, which never returns. Help
/// returns immediately and touches nothing.
#[test]
fn watch_help_prints_usage_and_never_starts_the_watcher() {
    let (_scratch, dir) = empty_dir("help-watch");
    let before = footprint(&dir);

    let (code, out, err) = run(&dir, &["watch", "--help"]);
    assert_eq!(code, 0, "{err}");
    let payload = json(&out);
    assert_eq!(payload["command"], "watch");
    assert!(payload["usage"].as_str().unwrap().starts_with("napl watch"));
    assert_eq!(footprint(&dir), before, "watch --help changed nothing");
}

/// The short spelling is the same read.
#[test]
fn the_short_help_flag_is_answered_the_same_way() {
    let (_scratch, dir) = empty_dir("help-short");
    let (code, out, _) = run(&dir, &["status", "-h"]);
    assert_eq!(code, 0);
    assert_eq!(json(&out)["command"], "status");
}

/// `napl help` lists every registered command with its summary, and
/// `napl help <command>` states that command's exact usage and flag table. Both
/// are pure reads: the store's bytes are untouched.
#[test]
fn help_lists_every_command_and_per_command_help_states_exact_usage() {
    let (_scratch, ws) = workspace_with_committed_module("help-list");
    let before = footprint(&ws);

    let (code, out, err) = run(&ws, &["help"]);
    assert_eq!(code, 0, "{err}");
    let listed = json(&out);
    let names: Vec<String> = listed["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap().to_string())
        .collect();
    for expected in [
        "add", "agent", "blame", "cat-file", "check", "commit", "cost", "diff", "edit", "fsck",
        "gc", "init", "lint", "log", "lsp", "mv", "notes", "p", "prompt", "q", "recover",
        "restore", "show", "status", "surface", "watch", "write",
    ] {
        assert!(names.contains(&expected.to_string()), "help lists {expected}");
    }
    assert!(
        listed["commands"]
            .as_array()
            .unwrap()
            .iter()
            .all(|entry| !entry["summary"].as_str().unwrap().is_empty()),
        "every listed command carries a summary"
    );

    let (code, out, err) = run(&ws, &["help", "add"]);
    assert_eq!(code, 0, "{err}");
    let add = json(&out);
    assert_eq!(add["command"], "add");
    assert!(add["usage"].as_str().unwrap().contains("napl add <candidate-dir>"));
    let flags: Vec<&str> = add["flags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|flag| flag["name"].as_str().unwrap())
        .collect();
    assert!(flags.contains(&"--module"));
    assert!(
        add["flags"]
            .as_array()
            .unwrap()
            .iter()
            .all(|flag| flag["arity"].is_number() && !flag["meaning"].as_str().unwrap().is_empty()),
        "each flag states its arity and meaning"
    );

    assert_eq!(footprint(&ws), before, "help changed no bytes");
}

/// A help flag anywhere in the arguments wins, and the command never runs.
#[test]
fn a_help_flag_after_other_arguments_still_short_circuits_the_command() {
    let (_scratch, dir) = empty_dir("help-late");
    let before = footprint(&dir);
    let (code, out, _) = run(&dir, &["lint", "rust", "--help"]);
    assert_eq!(code, 0);
    assert_eq!(json(&out)["command"], "lint");
    assert_eq!(footprint(&dir), before);
}

// -------------------------------------------------------- strict parsing

/// An undeclared flag is a usage error before the command runs: canonical JSON
/// on stderr naming the flag, listing the valid ones, suggesting the nearest by
/// edit distance, restating the exact usage line, and exit 2.
#[test]
fn an_unknown_flag_names_itself_suggests_the_nearest_and_never_executes() {
    let (_scratch, ws) = workspace_with_committed_module("strict-flag");
    let before = footprint(&ws);

    let (code, out, err) = run(&ws, &["add", "candidate", "--modul", "greeting"]);
    assert_eq!(code, 2, "the pinned usage-error code");
    assert!(out.is_empty(), "nothing goes to stdout: {out}");
    let payload = json(&err);
    assert_eq!(payload["outcome"], "usage");
    assert_eq!(payload["command"], "add");
    assert_eq!(payload["unknown"], "--modul");
    assert_eq!(payload["suggestion"], "--module");
    assert!(payload["detail"].as_str().unwrap().contains("--modul"));
    assert!(payload["usage"].as_str().unwrap().contains("napl add"));
    let valid: Vec<&str> = payload["validFlags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|flag| flag["name"].as_str().unwrap())
        .collect();
    assert!(valid.contains(&"--module"));
    assert_eq!(footprint(&ws), before, "the command did not execute");
}

/// A flag far from anything declared is still refused, just without a guess.
#[test]
fn an_unknown_flag_with_no_near_neighbour_suggests_nothing() {
    let (_scratch, ws) = workspace_with_committed_module("strict-far");
    let (code, out, err) = run(&ws, &["status", "--wildly-unrelated-flag", "x"]);
    assert_eq!(code, 2);
    assert!(out.is_empty());
    let payload = json(&err);
    assert_eq!(payload["unknown"], "--wildly-unrelated-flag");
    assert_eq!(payload["suggestion"], Value::Null);
}

/// `init` declares no flags, so even the flag every other command takes is a
/// usage error for it. Like `git init`, the directory is the whole story.
#[test]
fn init_refuses_a_flag_it_does_not_declare() {
    let (_scratch, dir) = empty_dir("strict-init");
    let (code, out, err) = run(&dir, &["init", "--workspace", "/somewhere"]);
    assert_eq!(code, 2);
    assert!(out.is_empty());
    assert_eq!(json(&err)["unknown"], "--workspace");
    assert!(!dir.join(".napl").exists(), "the refusal initialized nothing");
}

/// An unknown command is the same class of failure and the same exit code.
#[test]
fn an_unknown_command_exits_two_on_stderr_and_suggests_the_nearest() {
    let (_scratch, dir) = empty_dir("strict-command");
    let (code, out, err) = run(&dir, &["statis"]);
    assert_eq!(code, 2);
    assert!(out.is_empty());
    let payload = json(&err);
    assert_eq!(payload["outcome"], "usage");
    assert_eq!(payload["unknown"], "statis");
    assert_eq!(payload["suggestion"], "status");
    assert!(payload["validCommands"]
        .as_array()
        .unwrap()
        .contains(&Value::String("status".into())));
}

/// A missing required flag is a usage error too, and it restates the exact
/// usage line so the error teaches the grammar.
#[test]
fn a_missing_required_flag_exits_two_and_restates_the_usage_line() {
    let (_scratch, ws) = workspace_with_committed_module("strict-missing");
    let (code, out, err) = run(&ws, &["commit"]);
    assert_eq!(code, 2);
    assert!(out.is_empty());
    let payload = json(&err);
    assert_eq!(payload["outcome"], "usage");
    assert_eq!(payload["command"], "commit");
    assert_eq!(payload["usage"], "napl commit --staged <record>");
    assert!(payload["detail"].as_str().unwrap().contains("--staged"));
}

/// The value of a declared flag is a value, never a flag to validate, so a
/// value that happens to look like a flag passes strict parsing untouched.
#[test]
fn a_flag_value_that_looks_like_a_flag_is_not_parsed_as_one() {
    let (_scratch, ws) = workspace_with_committed_module("strict-value");
    let (code, _out, err) = run(&ws, &["log", "--module", "--not-a-flag"]);
    assert_eq!(code, 0, "the value was consumed as a value: {err}");
}

// --------------------------------------------------------------- lint

/// With no declared roots the reachability analysis has no prerequisite to run
/// on, and reporting `findings: []` under exit 0 would read as "nothing is
/// wrong" when the truth is "nothing was checked". The refusal is loud.
#[test]
fn lint_without_declared_roots_refuses_loudly_and_reports_no_findings() {
    let (_scratch, ws) = workspace_with_committed_module("lint-loud");
    let (code, out, err) = run(&ws, &["lint", "rust"]);
    assert_eq!(code, 2, "the pinned usage-error code");
    assert!(out.is_empty(), "no findings list under exit 0: {out}");
    let payload = json(&err);
    assert_eq!(payload["missing"], "roots");
    assert_eq!(payload["unreachableAnalysis"], "refused");
    assert!(payload["declaration"].as_str().unwrap().contains("roots:"));
    assert!(payload["detail"].as_str().unwrap().contains("roots"));
    assert!(
        payload.get("findings").is_none(),
        "the findings field is absent on refusal, not empty"
    );
}

// ------------------------------------------------------- the cold start

/// The whole cold start, with the real binary and nothing configured: init in
/// an empty directory, a prompt written beside `.napl`, a candidate, add,
/// commit, and a status that reports the module as committed. A root-level
/// prompt means the workspace root is the crate directory, so the placement
/// root is the empty path and every owned glob is relative.
#[test]
fn a_fresh_workspace_with_a_root_level_prompt_commits_its_first_module() {
    let scratch = scratch("cold-start");
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(&ws).unwrap();

    let (code, out, err) = run(&ws, &["init"]);
    assert_eq!(code, 0, "{err}");
    let initialized = json(&out);
    assert_eq!(initialized["outcome"], "initialized");
    assert!(
        initialized["workspaceRoot"]
            .as_str()
            .unwrap()
            .ends_with("/ws"),
        "the success payload names the directory as the workspace root: {out}"
    );
    assert!(ws.join(".napl").is_dir());

    // The prompt sits beside `.napl`, at the workspace root. Its location is
    // the whole declaration: nothing configures placement.
    write(
        &ws.join("greeting.napl"),
        "---\nmodule: greeting\ndeps: []\ntargets: [rust]\n---\n# greeting\n\nA module at the workspace root exposing one greeting function.\n",
    );
    write(
        &ws.join("Cargo.toml"),
        "[package]\nname = \"greeting\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );

    let (code, out, err) = run(&ws, &["status", "--module", "greeting"]);
    assert_eq!(code, 0, "{err}");
    let plan = json(&out);
    assert_eq!(plan["plan"]["placementRoot"], "");
    assert_eq!(plan["plan"]["ownedGlobs"][0], "src/**");
    assert!(
        plan["plan"]["ownedGlobs"]
            .as_array()
            .unwrap()
            .iter()
            .all(|glob| !glob.as_str().unwrap().starts_with('/')),
        "an empty root never fabricates a leading separator: {out}"
    );
    assert_eq!(plan["plan"]["projectionOwned"][0], "src/lib.rs");

    let candidate = scratch.root.join("candidate");
    write(
        &candidate.join("src/greeting.rs"),
        "pub fn greeting() -> &'static str {\n    \"hello\"\n}\n",
    );
    let map = scratch.root.join("attribution.yaml");
    write(
        &map,
        "module: \"greeting\"\ntarget: \"rust\"\nstale: false\nentries:\n  - promptLines:\n      - 1\n      - 3\n    file: \"src/greeting.rs\"\n    lines:\n      - 1\n      - 3\n    note: \"the root-level module exposes one greeting function\"\n",
    );

    let (code, out, err) = run(
        &ws,
        &[
            "add",
            candidate.to_str().unwrap(),
            "--module",
            "greeting",
            "--attribution",
            map.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 0, "add failed: {err}{out}");
    let staged = json(&out);
    assert_eq!(staged["outcome"], "staged");
    let record = staged["record"].as_str().unwrap().to_string();

    let (code, out, err) = run(&ws, &["commit", "--staged", &record]);
    assert_eq!(code, 0, "commit failed: {err}{out}");
    let committed = json(&out);
    assert_eq!(committed["outcome"], "success");
    assert_eq!(committed["installed"][0], "src/greeting.rs");
    assert_eq!(committed["derivedProjections"][0], "src/lib.rs");
    assert_eq!(committed["attribution"], "fresh");

    assert!(ws.join("src/greeting.rs").is_file());
    assert_eq!(
        std::fs::read_to_string(ws.join("src/lib.rs")).unwrap(),
        "pub mod greeting;\n",
        "the crate-root projection derives at the workspace root"
    );

    let (code, out, err) = run(&ws, &["status", "rust"]);
    assert_eq!(code, 0, "{err}");
    let status = json(&out);
    assert_eq!(status["pending"].as_array().unwrap().len(), 0);
    assert_eq!(status["modules"][0]["module"], "greeting");
    assert_eq!(status["modules"][0]["pending"], false);
    assert_eq!(status["modules"][0]["attribution"]["status"], "fresh");

    let (code, out, _) = run(&ws, &["diff", "rust"]);
    assert_eq!(code, 0);
    assert_eq!(json(&out)["patch"], "");

    let (code, out, _) = run(&ws, &["fsck"]);
    assert_eq!(code, 0);
    assert_eq!(json(&out)["healthy"], true);
}

/// A workspace with one committed module, used by the tests above that need a
/// real store to prove a command did not touch it.
fn workspace_with_committed_module(label: &str) -> (Scratch, PathBuf) {
    let scratch = scratch(label);
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    let (code, _, err) = run(&ws, &["init"]);
    assert_eq!(code, 0, "{err}");
    write(
        &ws.join("crates/base/base.napl"),
        "---\nmodule: base\ndeps: []\ntargets: [rust]\n---\n# base\n\nA module with one function.\n",
    );
    write(
        &ws.join("crates/base/Cargo.toml"),
        "[package]\nname = \"base\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    (scratch, ws)
}
