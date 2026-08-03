//! The legacy side-ref refusal, its stale-wiring sibling, and the workspace that
//! came back from either.
//!
//! Every case lays out its own throwaway repository by hand, so nothing here
//! reads or depends on the repository this suite happens to run inside. Laying
//! it out by hand is also what the toolchain does: the question is whether a
//! `refs/heads/napl-store` is there, and that is a file, loose or packed.

mod common;

use common::{commit, commit_ok, commit_receipt, draft, napl, napl_source, rust_candidate, scratch, Scratch};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const BASE_LIB: &str = "pub fn greet() -> &'static str { \"hi\" }\n";
const NEXT_LIB: &str = "pub fn greet() -> &'static str { \"hello\" }\n";

/// A workspace with two modules, inside a repository of its own.
fn workspace(label: &str) -> (Scratch, PathBuf) {
    let scratch = scratch(label);
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(ws.join(".git/refs/heads")).unwrap();
    std::fs::create_dir_all(ws.join(".git/objects")).unwrap();
    std::fs::write(ws.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    napl_source(&ws, "leaf", &[], "The leaf.");
    napl_source(&ws, "consumer", &["leaf"], "The consumer.");
    (scratch, ws)
}

/// Plant the retired ref the way a legacy clone carries it.
fn plant_legacy_ref(ws: &Path) {
    std::fs::write(
        ws.join(".git/refs/heads/napl-store"),
        "e5a349c49974f1dddf9c33e87d3dc263872e4cd0\n",
    )
    .unwrap();
}

/// The same ref, packed instead of loose: the other spelling a real clone uses.
fn plant_packed_legacy_ref(ws: &Path) {
    std::fs::write(
        ws.join(".git/packed-refs"),
        "# pack-refs with: peeled fully-peeled sorted \ne5a349c49974f1dddf9c33e87d3dc263872e4cd0 refs/heads/napl-store\n",
    )
    .unwrap();
}

/// What a legacy clone actually looks like: its objects are on the branch, so
/// the working tree's object directory is empty beside a HEAD that names a
/// snapshot only the branch holds.
fn take_objects_to_the_branch(ws: &Path, label: &str) {
    let objects = ws.join(".napl/store/objects");
    let parked = ws.join(format!(".napl/store/parked-{label}"));
    std::fs::rename(&objects, &parked).unwrap();
    std::fs::create_dir_all(&objects).unwrap();
}

fn refusal(payload: &Value) -> &Value {
    &payload["legacyStoreRef"]
}

#[test]
fn a_legacy_clone_refuses_a_commit_and_names_the_whole_recipe() {
    let (scratch, ws) = workspace("legacy-refusal");
    let candidate = rust_candidate(&scratch, "leaf", "leaf", BASE_LIB);
    commit_ok(&scratch, &ws, "leaf", "leaf", &candidate);

    let head_before = std::fs::read_to_string(ws.join(".napl/store/HEAD")).unwrap();
    let next = rust_candidate(&scratch, "leaf-2", "leaf", NEXT_LIB);
    let receipt = draft(&scratch, &ws, "leaf-2", "leaf", &next, None);
    take_objects_to_the_branch(&ws, "recipe");
    plant_legacy_ref(&ws);

    let result = commit_receipt(&ws, &receipt, &next);
    assert_ne!(result.exit_code, 0, "a legacy clone cannot write");
    let payload: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("mapping-integrity"));
    assert_eq!(
        refusal(&payload)["state"],
        json!("objects-still-on-the-branch")
    );

    let detail = payload["detail"].as_str().expect("the refusal explains");
    assert!(
        detail.contains("refs/heads/napl-store"),
        "the refusal names the ref: {detail}"
    );
    for step in [
        "create the objects directory",
        "check out the store branch's tree into it",
        "commit it on the code branch",
        "delete the ref locally and on every remote",
        "lifting any delete protection",
    ] {
        assert!(
            detail.contains(step),
            "the refusal names the step {step:?}: {detail}"
        );
    }

    let commands: Vec<&str> = refusal(&payload)["commands"]
        .as_array()
        .expect("the refusal carries the exact commands")
        .iter()
        .map(|c| c.as_str().unwrap())
        .collect();
    assert_eq!(commands.len(), 4, "one per step: {commands:?}");
    assert!(
        commands[0].starts_with("mkdir -p .napl/store/objects"),
        "the first command creates the directory: {commands:?}"
    );
    assert!(
        commands[1].contains("refs/heads/napl-store"),
        "the second checks the branch tree out: {commands:?}"
    );
    assert!(
        commands[2].contains("git commit"),
        "the third commits it: {commands:?}"
    );
    assert!(
        commands[3].contains("--delete napl-store"),
        "and the fourth deletes the ref on the remote too: {commands:?}"
    );

    assert_eq!(
        std::fs::read_to_string(ws.join(".napl/store/HEAD")).unwrap(),
        head_before,
        "and the refusal wrote nothing"
    );
}

#[test]
fn a_stale_ref_beside_a_store_that_holds_objects_teaches_only_the_deletion() {
    let (scratch, ws) = workspace("legacy-stale");
    let candidate = rust_candidate(&scratch, "leaf", "leaf", BASE_LIB);
    commit_ok(&scratch, &ws, "leaf", "leaf", &candidate);
    plant_legacy_ref(&ws);

    let next = rust_candidate(&scratch, "leaf-2", "leaf", NEXT_LIB);
    let result = commit(&scratch, &ws, "leaf-2", "leaf", &next);
    assert_ne!(result.exit_code, 0, "stale wiring still refuses");
    let payload: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("mapping-integrity"));
    assert_eq!(
        refusal(&payload)["state"],
        json!("objects-already-in-the-working-tree")
    );

    let detail = payload["detail"].as_str().unwrap();
    assert!(
        detail.contains("stale wiring") && detail.contains("nothing needs migrating"),
        "the refusal says the objects are already here: {detail}"
    );
    for absent in ["check out", "mkdir", "git archive"] {
        assert!(
            !detail.contains(absent),
            "and never asks for the migration again ({absent:?}): {detail}"
        );
    }

    let commands: Vec<&str> = refusal(&payload)["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap())
        .collect();
    assert_eq!(commands.len(), 1, "one step, not four: {commands:?}");
    assert!(
        commands[0].contains("napl-store"),
        "and it is the deletion: {commands:?}"
    );
}

#[test]
fn a_packed_legacy_ref_refuses_exactly_as_a_loose_one_does() {
    let (scratch, ws) = workspace("legacy-packed");
    let candidate = rust_candidate(&scratch, "leaf", "leaf", BASE_LIB);
    commit_ok(&scratch, &ws, "leaf", "leaf", &candidate);
    let next = rust_candidate(&scratch, "leaf-2", "leaf", NEXT_LIB);
    let receipt = draft(&scratch, &ws, "leaf-2", "leaf", &next, None);
    take_objects_to_the_branch(&ws, "packed");
    plant_packed_legacy_ref(&ws);

    let result = commit_receipt(&ws, &receipt, &next);
    assert_ne!(result.exit_code, 0, "packed or loose, it is the same ref");
    let payload: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("mapping-integrity"));
    assert_eq!(
        refusal(&payload)["state"],
        json!("objects-still-on-the-branch")
    );
}

#[test]
fn a_workspace_whose_legacy_ref_was_materialized_and_deleted_answers_clean() {
    let (scratch, ws) = workspace("legacy-materialized");
    let candidate = rust_candidate(&scratch, "leaf", "leaf", BASE_LIB);
    commit_ok(&scratch, &ws, "leaf", "leaf", &candidate);

    plant_legacy_ref(&ws);
    let next = rust_candidate(&scratch, "leaf-2", "leaf", NEXT_LIB);
    assert_ne!(
        commit(&scratch, &ws, "leaf-2", "leaf", &next).exit_code,
        0,
        "the workspace refuses while the ref is there"
    );

    std::fs::remove_file(ws.join(".git/refs/heads/napl-store")).unwrap();

    let status = napl(&ws, &["status"]);
    assert_eq!(status.exit_code, 0, "status answers again");
    let value: Value = serde_json::from_slice(&status.stdout).unwrap();
    let head = std::fs::read_to_string(ws.join(".napl/store/HEAD")).unwrap();
    assert_eq!(
        value["head"].as_str().unwrap(),
        head.trim(),
        "and it answers about the tracked head"
    );

    let fsck = napl(&ws, &["fsck"]);
    assert_eq!(fsck.exit_code, 0, "fsck is healthy");
    let findings: Value = serde_json::from_slice(&fsck.stdout).unwrap();
    assert_eq!(findings["findings"], json!([]));

    let shown = napl(&ws, &["cat-file", head.trim()]);
    assert_eq!(shown.exit_code, 0, "and the objects read back");
    assert!(!shown.stdout.is_empty());
}
