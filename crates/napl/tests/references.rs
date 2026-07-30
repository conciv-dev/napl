//! Reference records: an attribution entry carries a direction and a
//! provenance block, validation stays referential and direction-blind, and
//! staleness reads at both endpoints from the records and the working tree.

mod common;

use std::path::{Path, PathBuf};

use common::{add_then_commit, head, napl_json, napl_source, read, scratch, write, Scratch};
use serde_json::{json, Value};

const BODY: &str = "Expose a greeting.\nAnd expose one more.";
const LIB: &str = "pub fn greet() {}\npub fn other() {}\n";

fn one_module(label: &str) -> (Scratch, PathBuf) {
    let scratch = scratch(label);
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    napl_source(&ws, "base", &[], BODY);
    (scratch, ws)
}

fn candidate(scratch: &Scratch, label: &str) -> PathBuf {
    common::rust_candidate(scratch, label, "base", LIB)
}

fn record(entry_body: &str) -> String {
    format!("module: base\ntarget: rust\nentries:\n{entry_body}")
}

fn prompt_to_code_entry() -> String {
    String::from(
        "  - promptLines:\n      - 1\n      - 2\n    file: crates/base/src/api.rs\n    lines:\n      - 1\n      - 2\n    note: greet and other\n",
    )
}

fn attribution_file(scratch: &Scratch, label: &str, text: &str) -> PathBuf {
    let path = scratch.root.join(format!("attribution-{label}.yaml"));
    write(&path, text);
    path
}

fn base_sections(ws: &Path) -> Vec<Value> {
    let document = napl_json(ws, &["q", "."]);
    document["modules"]
        .as_array()
        .and_then(|modules| modules.iter().find(|module| module["name"] == json!("base")))
        .and_then(|module| module["sections"].as_array().cloned())
        .expect("the base module carries sections")
}

fn attributed_section(ws: &Path) -> Value {
    base_sections(ws)
        .into_iter()
        .find(|section| !section["files"].as_array().unwrap_or(&Vec::new()).is_empty())
        .expect("the attributed section is served")
}

fn overwrite(path: &Path, contents: &str) {
    let mut permissions = std::fs::metadata(path)
        .expect("the installed file is readable")
        .permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        permissions.set_mode(0o644);
    }
    #[cfg(not(unix))]
    {
        permissions.set_readonly(false);
    }
    std::fs::set_permissions(path, permissions).expect("the installed file is writable");
    std::fs::write(path, contents).expect("the hand edit lands");
}

#[test]
fn a_code_to_prompt_entry_stages_and_is_served_with_its_direction() {
    let (scratch, ws) = one_module("ref-direction");
    let dir = candidate(&scratch, "ref-direction");
    let map = attribution_file(
        &scratch,
        "ref-direction",
        &record(&format!(
            "{}    direction: code_to_prompt\n",
            prompt_to_code_entry()
        )),
    );
    let result = add_then_commit(&ws, "base", &dir, Some(&map));
    assert_eq!(
        result.exit_code,
        0,
        "{}",
        String::from_utf8_lossy(&result.stdout)
    );
    assert_eq!(attributed_section(&ws)["direction"], json!("code_to_prompt"));
    let view = read(&ws.join(".napl/attribution/base.yaml"));
    assert!(view.contains("direction: code_to_prompt"), "{view}");
}

#[test]
fn entries_recorded_before_directions_read_as_prompt_to_code_unchanged() {
    let (scratch, ws) = one_module("ref-migration");
    let dir = candidate(&scratch, "ref-migration");
    let map = attribution_file(&scratch, "ref-migration", &record(&prompt_to_code_entry()));
    let result = add_then_commit(&ws, "base", &dir, Some(&map));
    assert_eq!(result.exit_code, 0);
    let section = attributed_section(&ws);
    assert_eq!(section["direction"], json!("prompt_to_code"));
    assert_eq!(section["note"], json!("greet and other"));
    let view = read(&ws.join(".napl/attribution/base.yaml"));
    assert!(!view.contains("direction:"), "{view}");
    assert!(!view.contains("provenance:"), "{view}");
}

#[test]
fn provenance_is_served_with_the_entry_and_absent_fields_read_unavailable() {
    let (scratch, ws) = one_module("ref-provenance");
    let dir = candidate(&scratch, "ref-provenance");
    let map = attribution_file(
        &scratch,
        "ref-provenance",
        &record(&format!(
            "{}    provenance:\n      model: claude-opus-4-8\n",
            prompt_to_code_entry()
        )),
    );
    let result = add_then_commit(&ws, "base", &dir, Some(&map));
    assert_eq!(
        result.exit_code,
        0,
        "{}",
        String::from_utf8_lossy(&result.stdout)
    );
    let provenance = attributed_section(&ws)["provenance"].clone();
    assert_eq!(provenance["model"], json!("claude-opus-4-8"));
    assert_eq!(provenance["timestamp"], json!("unavailable"));
    assert_eq!(provenance["toolVersion"], json!("unavailable"));
    assert_eq!(provenance["usage"], json!("unavailable"));
}

#[test]
fn a_hand_edit_to_the_code_side_reads_stale_on_both_endpoints() {
    let (scratch, ws) = one_module("ref-code-drift");
    let dir = candidate(&scratch, "ref-code-drift");
    let map = attribution_file(&scratch, "ref-code-drift", &record(&prompt_to_code_entry()));
    assert_eq!(add_then_commit(&ws, "base", &dir, Some(&map)).exit_code, 0);

    let before = attributed_section(&ws);
    assert_eq!(before["referenceStatus"], json!("fresh"));
    assert_eq!(before["staleEndpoints"], json!([]));
    let installed_head = head(&ws);

    overwrite(
        &ws.join("crates/base/src/api.rs"),
        "pub fn greet() {}\npub fn other() { }\n",
    );

    let after = attributed_section(&ws);
    assert_eq!(after["referenceStatus"], json!("stale"));
    assert_eq!(after["staleEndpoints"], json!(["code", "prompt"]));
    assert_eq!(head(&ws), installed_head, "drift records no transition");
}

#[test]
fn a_working_tree_prompt_edit_reads_stale_on_both_endpoints() {
    let (scratch, ws) = one_module("ref-prompt-drift");
    let dir = candidate(&scratch, "ref-prompt-drift");
    let map = attribution_file(&scratch, "ref-prompt-drift", &record(&prompt_to_code_entry()));
    assert_eq!(add_then_commit(&ws, "base", &dir, Some(&map)).exit_code, 0);
    assert_eq!(attributed_section(&ws)["referenceStatus"], json!("fresh"));
    let installed_head = head(&ws);

    napl_source(&ws, "base", &[], "Expose a greeting.\nAnd expose one more, differently.");

    let after = attributed_section(&ws);
    assert_eq!(after["referenceStatus"], json!("stale"));
    assert_eq!(after["staleEndpoints"], json!(["code", "prompt"]));
    assert_eq!(head(&ws), installed_head, "drift records no transition");
}

#[test]
fn a_code_to_prompt_reference_naming_a_missing_prompt_range_is_invalid_candidate() {
    let (scratch, ws) = one_module("ref-lie");
    let dir = candidate(&scratch, "ref-lie");
    let lie = record(
        "  - promptLines:\n      - 1\n      - 99\n    file: crates/base/src/api.rs\n    lines:\n      - 1\n      - 2\n    note: a claim the body cannot carry\n    direction: code_to_prompt\n",
    );
    let map = attribution_file(&scratch, "ref-lie", &lie);
    let result = add_then_commit(&ws, "base", &dir, Some(&map));
    assert_eq!(result.exit_code, 20, "{}", String::from_utf8_lossy(&result.stdout));
    let payload: Value = serde_json::from_slice(&result.stdout).expect("add emits JSON");
    assert_eq!(payload["outcome"], json!("invalid-candidate"));
    assert_eq!(payload["semanticStatePublished"], json!(false));
    assert!(payload["detail"].as_str().unwrap_or("").contains("the body has"));
}
