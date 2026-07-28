//! The porcelain additions: `napl init`, `napl watch`, and `napl q`.

mod common;

use common::{commit_ok, napl, napl_source, rust_candidate, scratch, write};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const BASE_LIB: &str = "pub fn greet() -> &'static str { \"hi\" }\n";

fn two_modules(label: &str) -> (common::Scratch, PathBuf) {
    let scratch = scratch(label);
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    napl_source(&ws, "leaf", &[], "The leaf.");
    napl_source(&ws, "consumer", &["leaf"], "The consumer.");
    (scratch, ws)
}

/// A byte snapshot of every file under the store.
fn store_snapshot(ws: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    collect(&ws.join(".napl").join("store"), &ws.join(".napl").join("store"), &mut out);
    out
}

fn collect(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(root, &path, out);
        } else if let Ok(bytes) = std::fs::read(&path) {
            let key = path.strip_prefix(root).unwrap().to_string_lossy().into_owned();
            out.insert(key, bytes);
        }
    }
}

// ------------------------------------------------------------------ init

#[test]
fn init_in_an_empty_directory_creates_the_store_skeleton_with_no_head() {
    let scratch = scratch("init-empty");
    let dir = scratch.root.join("fresh");
    std::fs::create_dir_all(&dir).unwrap();

    let result = napl(&dir, &["init"]);
    assert_eq!(result.exit_code, 0);
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("initialized"));
    assert_eq!(payload["created"], json!([".napl/store"]));
    assert!(dir.join(".napl/store/objects").is_dir(), "store skeleton exists");
    assert!(!dir.join(".napl/store/HEAD").exists(), "no head is written");
}

#[test]
fn init_in_an_existing_workspace_changes_nothing_and_says_so() {
    let scratch = scratch("init-existing");
    let dir = scratch.root.join("ws");
    std::fs::create_dir_all(&dir).unwrap();
    napl(&dir, &["init"]);
    let before = store_snapshot(&dir);

    let again = napl(&dir, &["init"]);
    assert_eq!(again.exit_code, 0);
    let payload: serde_json::Value = serde_json::from_slice(&again.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("already_initialized"));
    assert_eq!(payload["changed"], json!([]));
    assert_eq!(store_snapshot(&dir), before, "store bytes are untouched");
}

#[test]
fn init_never_overwrites_an_existing_store_with_commits() {
    let (scratch, ws) = two_modules("init-commits");
    let candidate = rust_candidate(&scratch, "leaf", "leaf", BASE_LIB);
    commit_ok(&scratch, &ws, "leaf", "leaf", &candidate);
    let before = store_snapshot(&ws);

    let again = napl(&ws, &["init"]);
    assert_eq!(again.exit_code, 0);
    let payload: serde_json::Value = serde_json::from_slice(&again.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("already_initialized"));
    assert_eq!(store_snapshot(&ws), before, "committed store bytes are unchanged");
}

// --------------------------------------------------------------------- q

#[test]
fn q_modules_lists_modules_in_canonical_order_with_byte_stable_output() {
    let (_scratch, ws) = two_modules("q-modules");
    let first = napl(&ws, &["q", "modules"]);
    assert_eq!(first.exit_code, 0);
    let second = napl(&ws, &["q", "modules"]);
    assert_eq!(first.stdout, second.stdout, "output is byte-stable across runs");

    let payload: serde_json::Value = serde_json::from_slice(&first.stdout).unwrap();
    let names: Vec<&str> = payload["modules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["module"].as_str().unwrap())
        .collect();
    assert_eq!(names, vec!["consumer", "leaf"]);
}

#[test]
fn q_rejects_an_unknown_operation_without_touching_the_store() {
    let (scratch, ws) = two_modules("q-unknown");
    let candidate = rust_candidate(&scratch, "leaf", "leaf", BASE_LIB);
    commit_ok(&scratch, &ws, "leaf", "leaf", &candidate);
    let before = store_snapshot(&ws);

    let result = napl(&ws, &["q", "nonsense"]);
    assert_ne!(result.exit_code, 0, "unknown operation exits nonzero");
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("unknown_operation"));
    assert_eq!(store_snapshot(&ws), before, "the store is untouched");
}

#[test]
fn q_history_equals_the_log_commands_data_source() {
    let (scratch, ws) = two_modules("q-history");
    let candidate = rust_candidate(&scratch, "leaf", "leaf", BASE_LIB);
    commit_ok(&scratch, &ws, "leaf", "leaf", &candidate);

    let q = napl(&ws, &["q", "history", "leaf"]);
    assert_eq!(q.exit_code, 0);
    let log = napl(&ws, &["log", "--module", "leaf"]);
    assert_eq!(q.stdout, log.stdout, "q history is the log data source verbatim");
}

// ----------------------------------------------------------------- watch

#[test]
fn watch_recompiles_when_a_prompt_changes_and_publishes_nothing_semantic() {
    let (_scratch, ws) = two_modules("watch-recompile");
    let before = store_snapshot(&ws);

    let (digest, output) = napl::watch::poll(&ws, "");
    assert!(output.is_some(), "the first observation recompiles");
    let value = output.unwrap();
    assert!(value.get("waves").is_some(), "the emitted value is a compile artifact");
    assert!(value.get("diagnostic").is_none());

    // A save that leaves bytes identical produces no recompile.
    let (same_digest, again) = napl::watch::poll(&ws, &digest);
    assert_eq!(same_digest, digest);
    assert!(again.is_none(), "identical bytes produce no recompile");

    // Touching the leaf prompt changes the digest and recompiles.
    napl_source(&ws, "leaf", &[], "The leaf, reworded.");
    let (moved, changed) = napl::watch::poll(&ws, &digest);
    assert_ne!(moved, digest, "the content digest moved");
    assert!(changed.is_some(), "the change recompiles");

    assert_eq!(store_snapshot(&ws), before, "watch publishes no semantic state");
}

#[test]
fn watch_survives_a_malformed_prompt_and_reports_it_instead_of_dying() {
    let (_scratch, ws) = two_modules("watch-malformed");
    // Break the leaf prompt's frontmatter.
    write(
        &ws.join("crates/leaf/leaf.napl"),
        "---\nmodule: leaf\ndeps: [\ntargets: [rust]\n---\nbroken.\n",
    );

    let (_digest, output) = napl::watch::poll(&ws, "");
    let value = output.expect("a malformed workspace still produces output");
    assert_eq!(value["watch"], json!("diagnostic"), "the failure is a diagnostic");
    assert!(value["diagnostic"].is_string(), "the diagnostic carries detail");
}
