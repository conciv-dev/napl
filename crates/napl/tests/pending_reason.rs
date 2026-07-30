//! Pending is never a bare boolean: the reason it carries, over a real store
//! and a real workspace, through the real binary's own command surface.

mod common;

use std::path::PathBuf;

use common::{
    commit_with_attribution, napl_json, napl_source, rust_candidate, scratch, write, Scratch,
};
use serde_json::json;

/// A one-entry attribution map: the module's whole prompt line governs the whole
/// owned file, which is exactly true of these fixtures.
fn one_entry(module: &str, note: &str) -> String {
    format!(
        "module: {module}\ntarget: rust\nentries:\n  - promptLines:\n      - 1\n      - 1\n    file: crates/{module}/src/api.rs\n    lines:\n      - 1\n      - 1\n    note: {note}\n"
    )
}

/// Commit a candidate through the guarded path with a real attribution update,
/// which is what records the prompt identity the pending reason reads back.
fn land(
    scratch: &Scratch,
    workspace: &std::path::Path,
    label: &str,
    module: &str,
    candidate: &std::path::Path,
) {
    let result = commit_with_attribution(
        scratch,
        workspace,
        label,
        module,
        candidate,
        &one_entry(module, "the whole module"),
    );
    assert_eq!(
        result.exit_code,
        0,
        "landing {module}: {}",
        String::from_utf8_lossy(&result.stdout)
    );
}

const LEAF_OLD: &str = "pub fn leaf_old() {}\n";
const LEAF_NEW: &str = "pub fn leaf_new() {}\n";
const MIDDLE_LIB: &str = "pub fn middle() {}\n";
const TOP_LIB: &str = "pub fn top() {}\n";
const BASE_LIB: &str = "pub fn greet() -> &'static str { \"hi\" }\n";

/// A workspace holding `leaf`, `middle`, and `top` in a dependency chain, with
/// every module committed once.
fn chain_three(label: &str) -> (Scratch, PathBuf) {
    let scratch = scratch(label);
    let workspace = scratch.root.join("ws");
    std::fs::create_dir_all(&workspace).unwrap();
    napl_source(&workspace, "leaf", &[], "The leaf.");
    napl_source(&workspace, "middle", &["leaf"], "The middle.");
    napl_source(&workspace, "top", &["middle"], "The top.");

    let leaf = rust_candidate(&scratch, "leaf", "leaf", LEAF_OLD);
    land(&scratch, &workspace, "leaf", "leaf", &leaf);
    let middle = rust_candidate(&scratch, "middle", "middle", MIDDLE_LIB);
    land(&scratch, &workspace, "middle", "middle", &middle);
    let top = rust_candidate(&scratch, "top", "top", TOP_LIB);
    land(&scratch, &workspace, "top", "top", &top);
    (scratch, workspace)
}

/// A workspace holding `base` and `consumer`, with only `base` committed.
fn two_modules(label: &str) -> (Scratch, PathBuf) {
    let scratch = scratch(label);
    let workspace = scratch.root.join("ws");
    std::fs::create_dir_all(&workspace).unwrap();
    napl_source(&workspace, "base", &[], "Expose a greeting.");
    napl_source(&workspace, "consumer", &["base"], "Shout the greeting.");
    let base = rust_candidate(&scratch, "base", "base", BASE_LIB);
    land(&scratch, &workspace, "base", "base", &base);
    (scratch, workspace)
}

/// The `state` block `napl status --module` serves.
fn module_state(workspace: &std::path::Path, module: &str) -> serde_json::Value {
    napl_json(workspace, &["status", "rust", "--module", module])["state"].clone()
}

#[test]
fn a_pending_module_names_dependency_surface_moved_as_its_reason() {
    let (scratch, ws) = chain_three("dep-surface");
    // The leaf's public surface moves under a module that already committed
    // against the old one.
    let leaf = rust_candidate(&scratch, "leaf2", "leaf", LEAF_NEW);
    land(&scratch, &ws, "leaf2", "leaf", &leaf);

    let state = module_state(&ws, "middle");
    assert_eq!(state["pending"], json!(true));
    assert_eq!(state["pendingReason"], json!("dependency-surface-moved"));
    assert_eq!(state["pendingReasons"], json!(["dependency-surface-moved"]));
}

#[test]
fn a_pending_undrifted_module_says_the_landing_re_stamps_identical_bytes() {
    let (scratch, ws) = chain_three("reland");
    let leaf = rust_candidate(&scratch, "leaf2", "leaf", LEAF_NEW);
    land(&scratch, &ws, "leaf2", "leaf", &leaf);

    let state = module_state(&ws, "middle");
    assert_eq!(state["pending"], json!(true));
    assert_eq!(state["drift"], json!(false));
    assert_eq!(state["relandIdenticalBytes"], json!(true));

    // Drift is what makes a landing stamp new bytes, and it is the only thing
    // that does: touch the owned file and the same module stops promising it.
    write(&ws.join("crates/middle/src/api.rs"), "pub fn middle() { }\n");
    let drifted = module_state(&ws, "middle");
    assert_eq!(drifted["drift"], json!(true));
    assert_eq!(drifted["relandIdenticalBytes"], json!(false));
}

#[test]
fn a_never_committed_module_reads_pending_with_its_reason() {
    let (_scratch, ws) = two_modules("never");
    let state = module_state(&ws, "consumer");
    assert_eq!(state["tracked"], json!(false));
    assert_eq!(state["pending"], json!(true));
    assert_eq!(state["pendingReason"], json!("never-committed"));
    assert_eq!(state["relandIdenticalBytes"], json!(false));
}

#[test]
fn a_prompt_edit_reads_pending_as_source_changed() {
    let (_scratch, ws) = two_modules("source");
    let state = module_state(&ws, "base");
    assert_eq!(state["pending"], json!(false));
    assert_eq!(state["pendingReason"], json!(null));

    napl_source(&ws, "base", &[], "Expose a greeting, loudly.");
    let edited = module_state(&ws, "base");
    assert_eq!(edited["pending"], json!(true));
    assert_eq!(edited["pendingReason"], json!("source-changed"));
    assert_eq!(edited["pendingReasons"], json!(["source-changed"]));
}

#[test]
fn a_dependent_of_a_pending_module_names_the_dependency_as_its_reason() {
    // `top` is pending only because `middle` is in flight: its own key never
    // moved, and the reason it reads says exactly that rather than nothing.
    let (_scratch, ws) = chain_three("propagated");
    napl_source(&ws, "middle", &["leaf"], "The middle, restated.");

    let middle = module_state(&ws, "middle");
    assert_eq!(middle["pendingReason"], json!("source-changed"));
    let top = module_state(&ws, "top");
    assert_eq!(top["pending"], json!(true));
    assert_eq!(top["pendingReason"], json!("dependency-surface-moved"));
}

#[test]
fn a_module_that_is_not_pending_asserts_nothing_about_a_reason() {
    let (_scratch, ws) = chain_three("settled");
    let payload = napl_json(&ws, &["status", "rust"]);
    let modules = payload["modules"].as_array().expect("status lists modules");
    assert_eq!(modules.len(), 3);
    for module in modules {
        assert_eq!(module["pending"], json!(false), "{}", module["module"]);
        assert_eq!(module["pendingReason"], json!(null));
        assert_eq!(module["pendingReasons"], json!([]));
        assert_eq!(module["relandIdenticalBytes"], json!(null));
    }
    assert_eq!(payload["pending"], json!([]));
}
