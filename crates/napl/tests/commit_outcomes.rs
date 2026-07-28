//! The guarded transaction, end to end, over a real store and a real workspace.

mod common;

use common::{
    commit, commit_ok, display, draft, head, napl, napl_json, napl_source, read, rust_candidate,
    scratch, write, Scratch,
};
use serde_json::json;
use std::path::{Path, PathBuf};

const BASE_LIB: &str = "pub fn greet() -> &'static str { \"hi\" }\n";
const CONSUMER_LIB: &str = "pub fn shout() -> String { String::from(\"HI\") }\n";

/// A workspace holding `base` and `consumer`, with the store initialized.
fn two_modules(label: &str) -> (Scratch, PathBuf) {
    let scratch = scratch(label);
    let workspace = scratch.root.join("ws");
    std::fs::create_dir_all(&workspace).unwrap();
    napl_source(&workspace, "base", &[], "Expose a greeting.");
    napl_source(&workspace, "consumer", &["base"], "Shout the greeting.");
    (scratch, workspace)
}

#[test]
fn commit_installs_a_valid_candidate_against_an_unmoved_head() {
    let (scratch, ws) = two_modules("install");
    let candidate = rust_candidate(&scratch, "base", "base", BASE_LIB);
    let payload = commit_ok(&scratch, &ws, "base", "base", &candidate);

    assert_eq!(payload["outcome"], json!("success"));
    assert_eq!(payload["rebased"], json!(false));
    assert_eq!(payload["semanticStatePublished"], json!(true));
    assert!(payload["surfaceHash"].is_string());
    assert!(head(&ws).is_some(), "head advanced");
    assert_eq!(read(&ws.join("crates/base/src/api.rs")), BASE_LIB);
    assert_eq!(read(&ws.join("crates/base/src/lib.rs")), "pub mod api;\n");
    assert!(read(&ws.join("Cargo.toml")).contains("\"crates/base\","));
}

#[test]
fn a_recorded_surface_reextracts_byte_identically_from_committed_output() {
    let (scratch, ws) = two_modules("reextract");
    let candidate = rust_candidate(&scratch, "base", "base", BASE_LIB);
    let payload = commit_ok(&scratch, &ws, "base", "base", &candidate);

    // Re-extract from what was installed, not from what was submitted.
    let installed = rust_candidate(
        &scratch,
        "reextract",
        "base",
        &read(&ws.join("crates/base/src/api.rs")),
    );
    let entries = napl::workspace::scan_candidate(&installed).unwrap();
    let ingested =
        napl::candidate::ingest(&entries, napl::candidate::default_limits()).unwrap();
    let target = napl::target::builtin_target("rust").unwrap();
    let items = napl::surface::extract_surface(&target, "crates/base", &ingested.files).unwrap();
    assert_eq!(
        napl::surface::surface_hash("base", "rust", &items),
        payload["surfaceHash"].as_str().unwrap()
    );
}

#[test]
fn a_named_reexport_records_the_written_binding_and_no_resolved_signature() {
    let (scratch, ws) = two_modules("reexport");
    let dir = scratch.root.join("candidate-reexport");
    write(
        &dir.join("crates/base/Cargo.toml"),
        "[package]\nname = \"base\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write(
        &dir.join("crates/base/src/api.rs"),
        "pub mod inner;\npub use inner::Widget;\n",
    );
    write(
        &dir.join("crates/base/src/inner.rs"),
        "pub struct Widget { pub id: u32 }\n",
    );
    commit_ok(&scratch, &ws, "reexport", "base", &dir);

    let surface = napl_json(&ws, &["surface", "rust", "--module", "base"]);
    let items = surface["items"].as_array().unwrap();
    let binding = items
        .iter()
        .find(|item| item["path"] == json!("api::Widget"))
        .expect("the re-export is recorded");
    assert_eq!(binding["kind"], json!("use"));
    assert_eq!(binding["signature"], json!("pub use inner :: Widget ;"));
}

#[test]
fn a_moved_head_with_disjoint_footprints_rebases_and_installs() {
    let (scratch, ws) = two_modules("rebase");
    let base = rust_candidate(&scratch, "base", "base", BASE_LIB);
    commit_ok(&scratch, &ws, "base", "base", &base);

    // Draft against the head the consumer's producer saw...
    let consumer = rust_candidate(&scratch, "consumer", "consumer", CONSUMER_LIB);
    let receipt = draft(&scratch, &ws, "consumer", "consumer", &consumer, None);

    // ...then let an unrelated module land underneath it.
    napl_source(&ws, "other", &[], "An unrelated module.");
    let other = rust_candidate(&scratch, "other", "other", "pub fn other() {}\n");
    commit_ok(&scratch, &ws, "other", "other", &other);

    let result = napl(
        &ws,
        &[
            "commit",
            "--receipt",
            &display(&receipt),
            "--candidate",
            &display(&consumer),
            "--no-verify",
        ],
    );
    assert_eq!(
        result.exit_code,
        0,
        "{}",
        String::from_utf8_lossy(&result.stdout)
    );
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["rebased"], json!(true));
    // The projection was re-derived from the merged head, not carried across.
    let manifest = read(&ws.join("Cargo.toml"));
    for member in ["crates/base", "crates/consumer", "crates/other"] {
        assert!(manifest.contains(&format!("\"{member}\",")), "{manifest}");
    }
}

#[test]
fn two_concurrent_disjoint_commits_land_in_either_order_with_the_same_manifest() {
    let mut manifests: Vec<String> = Vec::new();
    for order in [["base", "other"], ["other", "base"]] {
        let (scratch, ws) = two_modules(&format!("order-{}", order[0]));
        napl_source(&ws, "other", &[], "An unrelated module.");
        for module in order {
            let lib = if module == "base" {
                BASE_LIB
            } else {
                "pub fn other() {}\n"
            };
            let candidate = rust_candidate(&scratch, module, module, lib);
            commit_ok(&scratch, &ws, module, module, &candidate);
        }
        manifests.push(read(&ws.join("Cargo.toml")));
    }
    assert_eq!(manifests[0], manifests[1], "manifest bytes are order-free");
    assert!(manifests[0].contains("\"crates/base\","));
    assert!(manifests[0].contains("\"crates/other\","));
}

#[test]
fn a_direct_dependencys_moved_surface_returns_stale_input() {
    let scratch = scratch("stale");
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    napl_source(&ws, "leaf", &[], "The leaf.");
    napl_source(&ws, "middle", &["leaf"], "The middle.");

    let leaf = rust_candidate(&scratch, "leaf", "leaf", "pub fn old_name() {}\n");
    commit_ok(&scratch, &ws, "leaf", "leaf", &leaf);

    let middle = rust_candidate(&scratch, "middle", "middle", "pub fn middle() {}\n");
    let receipt = draft(&scratch, &ws, "middle", "middle", &middle, None);

    // The leaf's public surface moves underneath the drafted receipt.
    let leaf2 = rust_candidate(&scratch, "leaf2", "leaf", "pub fn new_name() {}\n");
    commit_ok(&scratch, &ws, "leaf2", "leaf", &leaf2);
    let before = head(&ws);

    let result = napl(
        &ws,
        &[
            "commit",
            "--receipt",
            &display(&receipt),
            "--candidate",
            &display(&middle),
            "--no-verify",
        ],
    );
    assert_eq!(result.exit_code, 10, "stale-input exits 10");
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("stale-input"));
    assert_eq!(payload["retryable"], json!(true));
    assert_eq!(payload["semanticStatePublished"], json!(false));
    assert_eq!(head(&ws), before, "head did not advance");
}

#[test]
fn a_modules_own_moved_output_returns_base_output_changed() {
    let (scratch, ws) = two_modules("base-moved");
    let first = rust_candidate(&scratch, "first", "base", BASE_LIB);
    let second = rust_candidate(&scratch, "second", "base", "pub fn greet() -> u8 { 7 }\n");

    // Both receipts are drafted against the same empty base.
    let stale_receipt = draft(&scratch, &ws, "second", "base", &second, None);
    commit_ok(&scratch, &ws, "first", "base", &first);

    let result = napl(
        &ws,
        &[
            "commit",
            "--receipt",
            &display(&stale_receipt),
            "--candidate",
            &display(&second),
            "--no-verify",
        ],
    );
    assert_eq!(result.exit_code, 11, "base-output-changed exits 11");
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("base-output-changed"));
    assert_eq!(read(&ws.join("crates/base/src/api.rs")), BASE_LIB);
}

#[test]
fn a_glob_reexport_is_rejected_as_mapping_integrity_publishing_no_semantic_state() {
    let (scratch, ws) = two_modules("glob");
    let dir = scratch.root.join("candidate-glob");
    write(
        &dir.join("crates/base/Cargo.toml"),
        "[package]\nname = \"base\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write(
        &dir.join("crates/base/src/api.rs"),
        "mod inner;\npub use inner::*;\n",
    );
    write(&dir.join("crates/base/src/inner.rs"), "pub fn thing() {}\n");

    let result = commit(&scratch, &ws, "glob", "base", &dir);
    assert_eq!(result.exit_code, 22, "mapping-integrity exits 22");
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("mapping-integrity"));
    assert_eq!(payload["semanticStatePublished"], json!(false));
    assert_eq!(head(&ws), None, "no head was ever written");
    assert!(!ws.join("crates/base/src/api.rs").exists());
}

#[test]
fn a_candidate_outside_its_placement_root_is_an_invalid_candidate() {
    let (scratch, ws) = two_modules("outside");
    // The candidate claims to be `base` but writes into `elsewhere`.
    let dir = rust_candidate(&scratch, "outside", "elsewhere", BASE_LIB);
    let result = commit(&scratch, &ws, "outside", "base", &dir);
    assert_eq!(result.exit_code, 20, "invalid-candidate exits 20");
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("invalid-candidate"));
    assert_eq!(head(&ws), None);
}

#[test]
fn a_tampered_slice_hash_is_an_invalid_receipt() {
    let (scratch, ws) = two_modules("tampered");
    let candidate = rust_candidate(&scratch, "base", "base", BASE_LIB);
    let path = draft(&scratch, &ws, "base", "base", &candidate, None);

    let mut receipt: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    receipt["sliceHash"] = json!("0".repeat(64));
    write(&path, &String::from_utf8(common::canonical(&receipt)).unwrap());

    let result = napl(
        &ws,
        &[
            "commit",
            "--receipt",
            &display(&path),
            "--candidate",
            &display(&candidate),
        ],
    );
    assert_eq!(result.exit_code, 21, "invalid-receipt exits 21");
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("invalid-receipt"));
    assert_eq!(payload["semanticStatePublished"], json!(false));
    assert_eq!(head(&ws), None);
}

#[test]
fn oversized_evidence_is_a_resource_limit_with_nothing_published() {
    let (scratch, ws) = two_modules("evidence");
    let candidate = rust_candidate(&scratch, "base", "base", BASE_LIB);
    let evidence: Vec<serde_json::Value> = (0..32)
        .map(|_| json!({ "body": "{}", "mediaType": "application/vnd.claude-cli+json" }))
        .collect();
    let path = draft(
        &scratch,
        &ws,
        "base",
        "base",
        &candidate,
        Some(json!({ "evidence": evidence })),
    );

    let result = napl(
        &ws,
        &[
            "commit",
            "--receipt",
            &display(&path),
            "--candidate",
            &display(&candidate),
        ],
    );
    assert_eq!(result.exit_code, 23, "resource-limit exits 23");
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("resource-limit"));
    assert_eq!(payload["blobsPublished"], json!(false));
    assert_eq!(payload["provenancePublished"], json!(false));
    assert_eq!(head(&ws), None);
}

#[test]
fn tampering_the_candidate_after_ingestion_never_mixes_into_the_install() {
    let (scratch, ws) = two_modules("tamper");
    let candidate = rust_candidate(&scratch, "base", "base", BASE_LIB);
    let receipt = draft(&scratch, &ws, "base", "base", &candidate, None);

    // The bytes the producer signed for are replaced before commit reads them.
    write(
        &candidate.join("crates/base/src/api.rs"),
        "pub fn greet() -> &'static str { \"tampered\" }\n",
    );

    let result = napl(
        &ws,
        &[
            "commit",
            "--receipt",
            &display(&receipt),
            "--candidate",
            &display(&candidate),
        ],
    );
    // Either the receipt no longer describes the candidate, or the candidate
    // installs from immutable blobs; the one outcome ruled out is a mix.
    assert!(
        result.exit_code == 21 || result.exit_code == 0,
        "{}",
        String::from_utf8_lossy(&result.stdout)
    );
    if result.exit_code == 0 {
        assert_eq!(read(&ws.join("crates/base/src/api.rs")), BASE_LIB);
    } else {
        assert!(!ws.join("crates/base/src/api.rs").exists());
    }
}

#[test]
fn a_note_attaches_provenance_without_touching_semantic_state() {
    let (scratch, ws) = two_modules("notes");
    let candidate = rust_candidate(&scratch, "base", "base", BASE_LIB);
    let payload = commit_ok(&scratch, &ws, "base", "base", &candidate);
    let before = head(&ws);

    let note = napl_json(
        &ws,
        &[
            "notes",
            "add",
            "--to",
            payload["transition"].as_str().unwrap(),
            "--note",
            "reviewed by hand",
        ],
    );
    assert_eq!(note["outcome"], json!("success"));
    assert_eq!(note["semanticStatePublished"], json!(false));
    assert_eq!(head(&ws), before, "head is untouched");
}

#[test]
fn compiling_from_two_different_absolute_paths_gives_identical_artifacts() {
    let mut artifacts: Vec<Vec<u8>> = Vec::new();
    for label in ["rootA", "rootB"] {
        let scratch = scratch(label);
        let ws = scratch.root.join(label).join("nested").join("ws");
        std::fs::create_dir_all(&ws).unwrap();
        napl_source(&ws, "base", &[], "Expose a greeting.");
        napl_source(&ws, "consumer", &["base"], "Shout the greeting.");
        artifacts.push(napl(&ws, &["compile", "rust"]).stdout);
    }
    assert_eq!(artifacts[0], artifacts[1]);
}

#[test]
fn compile_never_writes_to_the_store() {
    let (_scratch, ws) = two_modules("readonly");
    let before = ws.join(".napl").exists();
    napl_json(&ws, &["compile", "rust"]);
    assert_eq!(ws.join(".napl").exists(), before, "compile stayed read-only");
}

#[test]
fn an_unknown_command_is_reported_rather_than_guessed() {
    let (_scratch, ws) = two_modules("unknown");
    let result = napl(&ws, &["frobnicate"]);
    assert_ne!(result.exit_code, 0);
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert!(payload["detail"].as_str().unwrap().contains("frobnicate"));
}

/// The store directory of a workspace.
pub fn store_dir(ws: &Path) -> PathBuf {
    ws.join(".napl").join("store")
}
