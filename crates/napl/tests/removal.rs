//! `napl remove`: the end of a module's tenancy, and the three refusals that
//! guard it.

mod common;

use common::{commit_ok, napl, napl_source, rust_candidate, scratch, Scratch};
use serde_json::{json, Value};
use std::path::PathBuf;

const LEAF_LIB: &str = "pub fn greet() -> &'static str { \"hi\" }\n";
const CONSUMER_LIB: &str = "pub fn shout() -> String { String::from(\"hey\") }\n";

/// A workspace with a leaf and a consumer that declares it as a dependency.
fn workspace(label: &str) -> (Scratch, PathBuf) {
    let scratch = scratch(label);
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    napl_source(&ws, "leaf", &[], "The leaf.");
    napl_source(&ws, "consumer", &["leaf"], "The consumer.");
    (scratch, ws)
}

fn remove(ws: &std::path::Path, module: &str) -> (i32, Value) {
    let result = napl(ws, &["remove", module]);
    let payload = serde_json::from_slice(&result.stdout).expect("remove emits JSON");
    (result.exit_code, payload)
}

#[test]
fn removing_a_leaf_drops_its_state_deletes_its_files_and_re_derives_the_projection() {
    let (scratch, ws) = workspace("remove-leaf");
    let leaf = rust_candidate(&scratch, "leaf", "leaf", LEAF_LIB);
    commit_ok(&scratch, &ws, "leaf", "leaf", &leaf);
    let consumer = rust_candidate(&scratch, "consumer", "consumer", CONSUMER_LIB);
    commit_ok(&scratch, &ws, "consumer", "consumer", &consumer);

    let projection = ws.join("crates/consumer/src/lib.rs");
    assert!(
        std::fs::read_to_string(&projection)
            .unwrap()
            .contains("pub mod api;"),
        "the consumer's entry file names it before the removal"
    );

    let (code, payload) = remove(&ws, "consumer");
    assert_eq!(code, 0, "{payload}");
    assert_eq!(payload["outcome"], json!("success"));
    assert_eq!(payload["kind"], json!("module-removed"));

    let deleted: Vec<&str> = payload["deleted"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(
        deleted.contains(&"crates/consumer/src/api.rs"),
        "the module's file is deleted: {deleted:?}"
    );
    assert!(
        !ws.join("crates/consumer/src/api.rs").exists(),
        "and it is gone from the working tree"
    );
    assert!(
        !ws.join(".napl/attribution/consumer.yaml").exists(),
        "its attribution record is closed"
    );
    assert!(
        !std::fs::read_to_string(&projection)
            .unwrap()
            .contains("pub mod api;"),
        "and the entry file stops naming it"
    );

    let status: Value =
        serde_json::from_slice(&napl(&ws, &["status"]).stdout).unwrap();
    let modules: Vec<&str> = status["modules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["module"].as_str().unwrap())
        .collect();
    assert!(
        !modules.contains(&"consumer"),
        "the snapshot holds no state for it: {modules:?}"
    );

    let fsck = napl(&ws, &["fsck"]);
    assert_eq!(fsck.exit_code, 0, "the store stays healthy");
    let findings: Value = serde_json::from_slice(&fsck.stdout).unwrap();
    assert_eq!(findings["findings"], json!([]));
}

#[test]
fn remove_refuses_a_module_another_committed_module_depends_on() {
    let (scratch, ws) = workspace("remove-dependency");
    let leaf = rust_candidate(&scratch, "leaf", "leaf", LEAF_LIB);
    commit_ok(&scratch, &ws, "leaf", "leaf", &leaf);
    let consumer = rust_candidate(&scratch, "consumer", "consumer", CONSUMER_LIB);
    commit_ok(&scratch, &ws, "consumer", "consumer", &consumer);

    let (code, payload) = remove(&ws, "leaf");
    assert_ne!(code, 0, "a depended-on module cannot leave");
    let detail = payload["detail"].as_str().expect("the refusal explains");
    assert!(
        detail.contains("consumer"),
        "the refusal names the dependent: {detail}"
    );
    assert!(
        ws.join("crates/leaf/src/api.rs").exists(),
        "and the refusal wrote nothing"
    );
    let status: Value =
        serde_json::from_slice(&napl(&ws, &["status"]).stdout).unwrap();
    let modules: Vec<&str> = status["modules"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["module"].as_str().unwrap())
        .collect();
    assert!(modules.contains(&"leaf"), "the module is still a tenant");
}

#[test]
fn remove_refuses_an_unknown_module() {
    let (scratch, ws) = workspace("remove-unknown");
    let leaf = rust_candidate(&scratch, "leaf", "leaf", LEAF_LIB);
    commit_ok(&scratch, &ws, "leaf", "leaf", &leaf);

    let (code, payload) = remove(&ws, "nobody");
    assert_ne!(code, 0, "there is no tenancy to end");
    assert_eq!(payload["outcome"], json!("mapping-integrity"));
    let detail = payload["detail"].as_str().unwrap();
    assert!(detail.contains("nobody"), "the refusal names it: {detail}");
}

#[test]
fn remove_refuses_drift_and_a_removed_modules_history_stays_readable() {
    let (scratch, ws) = workspace("remove-drift");
    let leaf = rust_candidate(&scratch, "leaf", "leaf", LEAF_LIB);
    commit_ok(&scratch, &ws, "leaf", "leaf", &leaf);

    let owned = ws.join("crates/leaf/src/api.rs");
    std::fs::write(&owned, "pub fn greet() -> &'static str { \"drifted\" }\n").unwrap();

    let (code, payload) = remove(&ws, "leaf");
    assert_ne!(code, 0, "an unseen edit is never what a removal removes");
    assert_eq!(payload["outcome"], json!("base-output-changed"));
    let detail = payload["detail"].as_str().unwrap();
    assert!(
        detail.contains("crates/leaf/src/api.rs"),
        "the refusal names the drift: {detail}"
    );
    assert!(owned.exists(), "and the drifted file is untouched");

    // Restore the committed bytes, and the same removal goes through.
    std::fs::write(&owned, LEAF_LIB).unwrap();
    let head_before = std::fs::read_to_string(ws.join(".napl/store/HEAD")).unwrap();
    let (code, payload) = remove(&ws, "leaf");
    assert_eq!(code, 0, "{payload}");

    let last_state = payload["historyRetained"]["lastState"].as_str().unwrap();
    let shown = napl(&ws, &["show", last_state]);
    assert_eq!(
        shown.exit_code, 0,
        "the removed module's last state still reads out of the store"
    );
    let shown_before = napl(&ws, &["show", head_before.trim()]);
    assert_eq!(
        shown_before.exit_code, 0,
        "and so does the snapshot that still held it"
    );
    let snapshot: Value = serde_json::from_slice(&shown_before.stdout).unwrap();
    let rendered = snapshot.to_string();
    assert!(
        rendered.contains("leaf"),
        "the prior snapshot still names the module: {rendered}"
    );
}
