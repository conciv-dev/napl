//! Working-tree reads, byte-exact retrieval, and pre-add validation: the
//! vectors the query prompt pins for `napl q --working-tree`,
//! `napl prompt --working-tree`, `napl prompt --bytes`, and `napl check`.

mod common;

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{commit_with_attribution, display, rust_candidate, scratch, write, Scratch};
use serde_json::Value;

const BIN: &str = env!("CARGO_BIN_EXE_napl");

/// Run the built binary against a workspace with optional stdin, returning
/// (exit code, stdout, stderr).
fn run(ws: &Path, args: &[&str], stdin: Option<&str>) -> (i32, String, String) {
    let mut command = Command::new(BIN);
    command.arg("--workspace").arg(display(ws));
    for arg in args {
        command.arg(arg);
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().expect("the napl binary spawns");
    {
        let mut sink = child.stdin.take().expect("stdin is piped");
        if let Some(text) = stdin {
            sink.write_all(text.as_bytes()).expect("stdin writes");
        }
    }
    let out = child.wait_with_output().expect("the binary runs to completion");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

const BODY: &str = "Line one.\nLine two.\nLine three.";

fn attribution(module: &str) -> String {
    format!(
        "module: {module}\ntarget: rust\nentries:\n  - promptLines:\n      - 1\n      - 3\n    file: crates/{module}/src/api.rs\n    lines:\n      - 1\n      - 1\n    note: the api\n"
    )
}

/// One committed module with fresh attribution over a three-line prompt body.
fn committed(label: &str) -> (Scratch, PathBuf) {
    let scratch = scratch(label);
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(ws.join(".napl")).unwrap();
    write(
        &ws.join("crates/base/base.napl"),
        &format!("---\nmodule: base\ndeps: []\ntargets: [rust]\n---\n{BODY}\n"),
    );
    let candidate = rust_candidate(&scratch, "base", "base", "pub fn greet() {}\n");
    let ok = commit_with_attribution(&scratch, &ws, "base", "base", &candidate, &attribution("base"));
    assert_eq!(ok.exit_code, 0, "{}", String::from_utf8_lossy(&ok.stdout));
    (scratch, ws)
}

/// Append a heading block that exists only in the working tree.
fn amend(ws: &Path) {
    let path = ws.join("crates/base/base.napl");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{text}\n## Pending\n\nAmended prose.\n")).unwrap();
}

fn document(ws: &Path, args: &[&str]) -> Value {
    let (code, stdout, stderr) = run(ws, args, None);
    assert_eq!(code, 0, "{stderr}");
    serde_json::from_str(&stdout).expect("the document is JSON")
}

fn base_sections(doc: &Value) -> Vec<Value> {
    doc["modules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == "base")
        .expect("the base module is served")["sections"]
        .as_array()
        .cloned()
        .unwrap()
}

/// Every byte under `.napl`, keyed by relative path: the proof a read wrote
/// nothing.
fn store_bytes(ws: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let root = ws.join(".napl");
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if let Ok(bytes) = std::fs::read(&path) {
                let key = path.strip_prefix(&root).unwrap().to_string_lossy().into_owned();
                out.insert(key, bytes);
            }
        }
    }
    out
}

#[test]
fn q_working_tree_enumerates_a_section_that_exists_only_in_the_working_tree() {
    let (_s, ws) = committed("wt-new-section");
    amend(&ws);

    let working = document(&ws, &["q", ".", "--working-tree"]);
    assert_eq!(working["workingTree"], Value::Bool(true));
    let sections = base_sections(&working);
    assert_eq!(sections.len(), 2, "{sections:#?}");
    assert_eq!(sections[1]["lines"], serde_json::json!([5, 7]));

    let committed_doc = document(&ws, &["q", "."]);
    assert!(
        committed_doc.get("workingTree").is_none(),
        "the committed document never claims a working-tree view"
    );
    let committed_sections = base_sections(&committed_doc);
    assert_eq!(
        committed_sections.len(),
        1,
        "the committed document still serves the committed prompt: {committed_sections:#?}"
    );
}

#[test]
fn working_tree_sections_carry_no_committed_head_and_mark_themselves() {
    let (_s, ws) = committed("wt-head-absent");
    amend(&ws);
    let sections = base_sections(&document(&ws, &["q", ".", "--working-tree"]));
    assert!(!sections.is_empty());
    for section in &sections {
        assert_eq!(section["workingTree"], Value::Bool(true));
        assert!(
            section.get("head").is_none(),
            "no hash is invented for uncommitted bytes: {section:#?}"
        );
    }
}

#[test]
fn the_working_tree_document_is_byte_stable_across_runs() {
    let (_s, ws) = committed("wt-stable");
    amend(&ws);
    let (first_code, first, _) = run(&ws, &["q", ".", "--working-tree"], None);
    let (second_code, second, _) = run(&ws, &["q", ".", "--working-tree"], None);
    assert_eq!(first_code, 0);
    assert_eq!(second_code, 0);
    assert_eq!(first, second, "the working-tree document is byte stable");
}

#[test]
fn prompt_working_tree_serves_the_pending_prompt_for_a_section_only_on_disk() {
    let (_s, ws) = committed("wt-prompt");
    amend(&ws);
    let sections = base_sections(&document(&ws, &["q", ".", "--working-tree"]));
    let selected = serde_json::to_string(&sections[1]).unwrap();
    let (code, stdout, stderr) = run(&ws, &["prompt", "--working-tree"], Some(&format!("{selected}\n")));
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("## Pending"), "{stdout}");
    assert!(stdout.contains("Amended prose."), "{stdout}");
}

#[test]
fn prompt_bytes_round_trips_the_exact_source_bytes_of_a_range() {
    let (_s, ws) = committed("wt-bytes");
    let doc = document(&ws, &["q", "."]);
    let head = doc["head"].as_str().unwrap().to_string();
    let selected = serde_json::json!({
        "head": head,
        "lines": [2, 3],
        "promptPath": "crates/base/base.napl",
    });
    let (code, stdout, stderr) = run(
        &ws,
        &["prompt", "--bytes"],
        Some(&format!("{}\n", serde_json::to_string(&selected).unwrap())),
    );
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stdout, "Line two.\nLine three.\n");
    assert!(!stdout.contains("###"), "no provenance header rides --bytes");
    assert!(!stdout.contains("Laws"), "no law closure rides --bytes");
}

#[test]
fn prompt_bytes_refuses_more_than_one_ref_as_a_usage_error() {
    let (_s, ws) = committed("wt-bytes-two");
    let doc = document(&ws, &["q", "."]);
    let head = doc["head"].as_str().unwrap().to_string();
    let one = serde_json::json!({
        "head": head,
        "lines": [1, 1],
        "promptPath": "crates/base/base.napl",
    });
    let two = serde_json::json!({
        "head": head,
        "lines": [2, 2],
        "promptPath": "crates/base/base.napl",
    });
    let stdin = format!(
        "{}\n{}\n",
        serde_json::to_string(&one).unwrap(),
        serde_json::to_string(&two).unwrap()
    );
    let (code, stdout, stderr) = run(&ws, &["prompt", "--bytes"], Some(&stdin));
    assert_eq!(code, 2, "{stderr}");
    assert!(stdout.is_empty());
    assert!(stderr.contains("stdin line 2"), "{stderr}");
}

#[test]
fn a_ref_carrying_both_a_head_and_working_tree_is_a_usage_error_naming_its_line() {
    let (_s, ws) = committed("wt-both");
    let doc = document(&ws, &["q", "."]);
    let head = doc["head"].as_str().unwrap().to_string();
    let bad = serde_json::json!({
        "head": head,
        "lines": [1, 1],
        "promptPath": "crates/base/base.napl",
        "workingTree": true,
    });
    let (code, _stdout, stderr) = run(
        &ws,
        &["prompt", "--working-tree"],
        Some(&format!("{}\n", serde_json::to_string(&bad).unwrap())),
    );
    assert_ne!(code, 0, "{stderr}");
    assert!(stderr.contains("stdin line 1"), "{stderr}");
}

#[test]
fn prompt_refuses_a_mix_of_working_tree_and_committed_refs() {
    let (_s, ws) = committed("wt-mix");
    let doc = document(&ws, &["q", "."]);
    let head = doc["head"].as_str().unwrap().to_string();
    let committed_ref = serde_json::json!({
        "head": head,
        "lines": [1, 1],
        "promptPath": "crates/base/base.napl",
    });
    let working_ref = serde_json::json!({
        "lines": [2, 2],
        "promptPath": "crates/base/base.napl",
        "workingTree": true,
    });
    let stdin = format!(
        "{}\n{}\n",
        serde_json::to_string(&committed_ref).unwrap(),
        serde_json::to_string(&working_ref).unwrap()
    );
    let (code, _stdout, stderr) = run(&ws, &["prompt"], Some(&stdin));
    assert_ne!(code, 0, "{stderr}");
    assert!(stderr.contains("stdin line 2"), "{stderr}");
}

#[test]
fn check_passes_a_valid_prompt_with_exit_zero_and_no_findings() {
    let (_s, ws) = committed("check-valid");
    let before = store_bytes(&ws);
    let path = display(&ws.join("crates/base/base.napl"));
    let (code, stdout, stderr) = run(&ws, &["check", &path], None);
    assert_eq!(code, 0, "{stderr}");
    let payload: Value = serde_json::from_str(&stdout).expect("findings are JSON");
    assert_eq!(payload["valid"], Value::Bool(true));
    assert_eq!(payload["findings"].as_array().unwrap().len(), 0);
    assert_eq!(payload["file"], "crates/base/base.napl");
    assert_eq!(before, store_bytes(&ws), "check never touches the store");
}

#[test]
fn check_reports_a_malformed_directive_with_a_finding_naming_its_line() {
    let (_s, ws) = committed("check-broken");
    let broken = ws.join("crates/base/broken.napl");
    write(
        &broken,
        "---\nmodule: broken\ndeps: []\ntargets: [rust]\n---\nProse.\n\n::: test\nname: broken\nexpect: {oops\n:::\n",
    );
    let before = store_bytes(&ws);
    let (code, stdout, stderr) = run(&ws, &["check", &display(&broken)], None);
    assert_eq!(code, 1, "{stderr}");
    let payload: Value = serde_json::from_str(&stdout).expect("findings are JSON");
    assert_eq!(payload["valid"], Value::Bool(false));
    let findings = payload["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1, "{findings:#?}");
    assert_eq!(findings[0]["file"], "crates/base/broken.napl");
    assert_eq!(findings[0]["line"], serde_json::json!(10));
    assert!(
        findings[0]["detail"].as_str().unwrap().contains("body line 5"),
        "{:#?}",
        findings[0]
    );
    assert_eq!(before, store_bytes(&ws), "check never touches the store");
}

#[test]
fn check_refuses_an_unreadable_path_as_usage() {
    let (_s, ws) = committed("check-missing");
    let (code, stdout, stderr) = run(&ws, &["check", &display(&ws.join("nope.napl"))], None);
    assert_eq!(code, 2, "{stdout}");
    assert!(stderr.contains("check-usage"), "{stderr}");
}
