//! Attribution rides the commit: the update is proven before install, the
//! escape hatch installs it stale, status reports freshness with a fix
//! directive, and a relocation recomputes only path prefixes.

mod common;

use common::{
    commit_with_attribution, display, draft, napl_json, napl_source, read, rust_candidate, scratch,
    write, Scratch,
};
use serde_json::json;
use std::path::{Path, PathBuf};

const BODY: &str = "Expose a greeting.\nAnd expose one more.";
const LIB: &str = "pub fn greet() {}\npub fn other() {}\n";

fn one_module(label: &str) -> (Scratch, PathBuf) {
    let scratch = scratch(label);
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    napl_source(&ws, "base", &[], BODY);
    (scratch, ws)
}

fn valid_attribution() -> String {
    entry_yaml(&[(1, 2, "crates/base/src/api.rs", 1, 2, "greet and other")])
}

fn entry_yaml(entries: &[(u32, u32, &str, u32, u32, &str)]) -> String {
    let mut out = String::from("module: base\ntarget: rust\nentries:\n");
    for (ps, pe, file, ls, le, note) in entries {
        out.push_str("  - promptLines:\n");
        out.push_str(&format!("      - {ps}\n      - {pe}\n"));
        out.push_str(&format!("    file: {file}\n    lines:\n"));
        out.push_str(&format!("      - {ls}\n      - {le}\n"));
        out.push_str(&format!("    note: {note}\n"));
    }
    out
}

fn base_status_attribution(ws: &Path) -> serde_json::Value {
    let report = napl_json(ws, &["status", "rust"]);
    report["modules"]
        .as_array()
        .and_then(|modules| modules.iter().find(|m| m["module"] == json!("base")))
        .map(|m| m["attribution"].clone())
        .expect("base module is in the status report")
}

fn direct_commit(ws: &Path, receipt: &Path, candidate: &Path, tail: &[&str]) -> napl::cli::CliResult {
    let mut attribution: Option<PathBuf> = None;
    let mut no_verify = false;
    let mut i = 0;
    while i < tail.len() {
        match tail[i] {
            "--no-verify" => {
                no_verify = true;
                i += 1;
            }
            "--attribution" => {
                attribution = Some(PathBuf::from(tail[i + 1]));
                i += 2;
            }
            _ => i += 1,
        }
    }
    let report = napl::commit::commit(ws, receipt, candidate, attribution.as_deref(), no_verify);
    napl::cli::CliResult {
        stdout: napl::canon::canonical_bytes(&report.payload),
        exit_code: napl::error::outcome_exit_code(report.outcome),
    }
}

#[test]
fn a_valid_attribution_update_installs_and_reads_fresh() {
    let (scratch, ws) = one_module("attr-valid");
    let candidate = rust_candidate(&scratch, "base", "base", LIB);
    let result = commit_with_attribution(&scratch, &ws, "base", "base", &candidate, &valid_attribution());
    assert_eq!(result.exit_code, 0, "{}", String::from_utf8_lossy(&result.stdout));
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["attribution"], json!("fresh"));

    assert_eq!(base_status_attribution(&ws)["status"], json!("fresh"));

    // The view is materialized where the language server reads it.
    let view = read(&ws.join(".napl/attribution/base.yaml"));
    assert!(view.contains("crates/base/src/api.rs"), "{view}");
    assert!(view.contains("stale: false"), "{view}");
}

#[test]
fn a_commit_without_an_attribution_update_fails_loudly() {
    let (scratch, ws) = one_module("attr-missing");
    let candidate = rust_candidate(&scratch, "base", "base", LIB);
    let receipt = draft(&scratch, &ws, "base", "base", &candidate, None);
    let result = direct_commit(&ws, &receipt, &candidate, &[]);
    assert_eq!(result.exit_code, 20, "{}", String::from_utf8_lossy(&result.stdout));
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("invalid-candidate"));
    let detail = payload["detail"].as_str().unwrap();
    assert!(detail.contains("no attribution update"), "{detail}");
    assert!(detail.contains("base"), "{detail}");
    assert_eq!(payload["semanticStatePublished"], json!(false));
}

#[test]
fn an_attribution_naming_an_unowned_file_is_rejected() {
    let (scratch, ws) = one_module("attr-unowned");
    let candidate = rust_candidate(&scratch, "base", "base", LIB);
    // The crate root lib.rs is a derived projection, never an owned output.
    let lie = entry_yaml(&[(1, 1, "crates/base/src/lib.rs", 1, 1, "wrong")]);
    let result = commit_with_attribution(&scratch, &ws, "base", "base", &candidate, &lie);
    assert_eq!(result.exit_code, 20);
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("invalid-candidate"));
    assert!(payload["detail"].as_str().unwrap().contains("owned output"));
}

#[test]
fn an_attribution_past_the_end_of_a_file_is_rejected() {
    let (scratch, ws) = one_module("attr-code-oob");
    let candidate = rust_candidate(&scratch, "base", "base", LIB);
    let lie = entry_yaml(&[(1, 1, "crates/base/src/api.rs", 1, 99, "past end")]);
    let result = commit_with_attribution(&scratch, &ws, "base", "base", &candidate, &lie);
    assert_eq!(result.exit_code, 20);
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert!(payload["detail"].as_str().unwrap().contains("the file has"));
}

#[test]
fn an_attribution_past_the_end_of_the_prompt_body_is_rejected() {
    let (scratch, ws) = one_module("attr-prompt-oob");
    let candidate = rust_candidate(&scratch, "base", "base", LIB);
    let lie = entry_yaml(&[(1, 99, "crates/base/src/api.rs", 1, 1, "past body")]);
    let result = commit_with_attribution(&scratch, &ws, "base", "base", &candidate, &lie);
    assert_eq!(result.exit_code, 20);
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert!(payload["detail"].as_str().unwrap().contains("the body has"));
}

#[test]
fn no_verify_installs_a_lying_update_and_records_it_stale() {
    let (scratch, ws) = one_module("attr-noverify");
    let candidate = rust_candidate(&scratch, "base", "base", LIB);
    let receipt = draft(&scratch, &ws, "base", "base", &candidate, None);
    // A mapping the compiler would reject installs anyway under the escape hatch.
    let lie_path = scratch.root.join("lie.yaml");
    write(&lie_path, &entry_yaml(&[(1, 99, "crates/base/src/api.rs", 1, 99, "unproven")]));
    let result = direct_commit(
        &ws,
        &receipt,
        &candidate,
        &["--attribution", &display(&lie_path), "--no-verify"],
    );
    assert_eq!(result.exit_code, 0, "{}", String::from_utf8_lossy(&result.stdout));
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["attribution"], json!("stale"));

    let attribution = base_status_attribution(&ws);
    assert_eq!(attribution["status"], json!("stale"));
    assert!(attribution["fix"]["directive"]
        .as_str()
        .unwrap()
        .contains("fresh attribution"));

    let view = read(&ws.join(".napl/attribution/base.yaml"));
    assert!(view.contains("stale: true"), "{view}");
}

#[test]
fn no_verify_without_an_update_leaves_attribution_absent() {
    let (scratch, ws) = one_module("attr-absent");
    let candidate = rust_candidate(&scratch, "base", "base", LIB);
    let receipt = draft(&scratch, &ws, "base", "base", &candidate, None);
    let result = direct_commit(&ws, &receipt, &candidate, &["--no-verify"]);
    assert_eq!(result.exit_code, 0);
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["attribution"], json!("absent"));

    let attribution = base_status_attribution(&ws);
    assert_eq!(attribution["status"], json!("absent"));
    assert_eq!(attribution["fix"]["command"], json!("commit"));
    assert!(!ws.join(".napl/attribution/base.yaml").exists());
}

#[test]
fn a_prompt_edit_marks_a_fresh_attribution_stale() {
    let (scratch, ws) = one_module("attr-prompt-edit");
    let candidate = rust_candidate(&scratch, "base", "base", LIB);
    let ok = commit_with_attribution(&scratch, &ws, "base", "base", &candidate, &valid_attribution());
    assert_eq!(ok.exit_code, 0);
    assert_eq!(base_status_attribution(&ws)["status"], json!("fresh"));

    // Editing the prompt body changes what the recorded mapping points at.
    napl_source(&ws, "base", &[], "Expose a greeting.\nAnd expose one more.\nNow a third line.");
    let attribution = base_status_attribution(&ws);
    assert_eq!(attribution["status"], json!("stale"));
    assert!(attribution["reason"].as_str().unwrap().contains("prompt"));
}

#[test]
fn the_receipt_derivation_folds_a_validated_usage_envelope() {
    let (scratch, ws) = one_module("attr-usage");
    let candidate = rust_candidate(&scratch, "base", "base", LIB);
    let envelope = scratch.root.join("usage.json");
    write(
        &envelope,
        "{\"type\":\"result\",\"model\":\"claude-opus-4-8\",\"usage\":{\"input_tokens\":100,\"output_tokens\":50,\"cache_read_input_tokens\":7}}",
    );
    let receipt = napl::authoring::draft_receipt(&ws, "rust", "base", &candidate, Some(&envelope))
        .expect("the usage envelope folds in");
    assert_eq!(receipt["reported"]["usage"]["model"], json!("claude-opus-4-8"));
    assert_eq!(receipt["reported"]["usage"]["input"], json!(100));
    assert_eq!(receipt["reported"]["usage"]["output"], json!(50));
    assert_eq!(receipt["reported"]["usage"]["cacheRead"], json!(7));
    let items = receipt["reported"]["evidence"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["mediaType"], json!("application/vnd.claude-cli+json"));
}

#[test]
fn the_receipt_derivation_refuses_a_malformed_usage_envelope() {
    let (scratch, ws) = one_module("attr-usage-bad");
    let candidate = rust_candidate(&scratch, "base", "base", LIB);
    let envelope = scratch.root.join("bad.json");
    write(&envelope, "{not a result envelope");
    let err = napl::authoring::draft_receipt(&ws, "rust", "base", &candidate, Some(&envelope))
        .expect_err("a malformed envelope is refused");
    assert_eq!(err.code, napl::error::OutcomeCode::InvalidReceipt);
}

#[test]
fn a_relocation_recomputes_only_the_path_prefix() {
    let mut record = napl::attribution::Attribution {
        module: "base".to_string(),
        target: "rust".to_string(),
        stale: false,
        entries: vec![napl::attribution::Entry {
            prompt_start: 3,
            prompt_end: 7,
            file: Some("crates/base/src/api.rs".to_string()),
            line_start: 10,
            line_end: 20,
            note: "unchanged content".to_string(),
            ..Default::default()
        }],
    };
    napl::attribution::remap_prefix(&mut record, "crates/base", "crates/renamed");
    let entry = &record.entries[0];
    assert_eq!(entry.file.as_deref(), Some("crates/renamed/src/api.rs"));
    assert_eq!((entry.prompt_start, entry.prompt_end), (3, 7));
    assert_eq!((entry.line_start, entry.line_end), (10, 20));
    assert_eq!(entry.note, "unchanged content");
}
