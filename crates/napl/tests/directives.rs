//! Body directive grammar, the `add`/`commit --staged` split, and the module
//! plan. These prove the vectors the napl prompt pins for this slice.

mod common;

use common::{add_then_commit, display, napl, napl_json, napl_source, rust_candidate, scratch, write, Scratch};
use napl::directive::{extract_cases, extract_validated};
use napl::error::OutcomeCode;
use serde_json::json;
use std::path::PathBuf;

const TWO_DIRECTIVES: &str = "Intro prose.\n\n::: test\nname: alpha\ngiven: { workspace: fixture, runs: 2 }\nexpect: { equal: true }\n:::\n\nMiddle prose.\n\n::: test\nname: beta\nexpect: { ok: true }\n:::\n";

#[test]
fn directive_case_extraction_is_deterministic() {
    let first = extract_cases(TWO_DIRECTIVES).expect("two well-formed cases");
    let second = extract_cases(TWO_DIRECTIVES).expect("two well-formed cases");
    assert_eq!(first.len(), 2);
    assert_eq!(first, second, "same bytes, same cases");

    let alpha = &first[0];
    assert_eq!(alpha.name, "alpha");
    assert_eq!(alpha.given, json!({ "workspace": "fixture", "runs": 2 }));
    assert_eq!(alpha.expect, json!({ "equal": true }));
    let beta = &first[1];
    assert_eq!(beta.name, "beta");
    assert_eq!(beta.given, json!(null), "an omitted given reads as null");
    assert_eq!(beta.expect, json!({ "ok": true }));
}

#[test]
fn an_unclosed_directive_block_is_a_compile_error_naming_its_opener() {
    let body = "Prose.\n\n::: test\nname: x\nexpect: { a: 1 }\n";
    let err = extract_cases(body).expect_err("an unclosed block is rejected");
    assert_eq!(err.code, OutcomeCode::MappingIntegrity);
    // The opener sits on body line 3.
    assert!(err.detail.contains("body line 3"), "{}", err.detail);
    assert!(err.detail.contains("never closed"), "{}", err.detail);
}

#[test]
fn an_unknown_directive_name_is_a_compile_error_never_prose() {
    let body = "Prose.\n\n::: frobnicate\nname: x\n:::\n";
    let err = extract_cases(body).expect_err("an unknown directive is rejected");
    assert_eq!(err.code, OutcomeCode::MappingIntegrity);
    assert!(err.detail.contains("unknown directive"), "{}", err.detail);
}

#[test]
fn a_duplicate_case_name_across_frontmatter_and_body_errors() {
    let body = "Prose.\n\n::: test\nname: alpha\nexpect: { ok: true }\n:::\n";
    // The frontmatter already declared a case named alpha.
    let err = extract_validated(body, &["alpha".to_string()])
        .expect_err("a duplicate across positions is rejected");
    assert_eq!(err.code, OutcomeCode::MappingIntegrity);
    assert!(err.detail.contains("duplicate case name"), "{}", err.detail);
}

#[test]
fn a_malformed_directive_block_fails_workspace_discovery() {
    // The parser is wired into source parsing: a malformed block is a compile
    // error surfaced through discovery, naming the prompt path and body line.
    let scratch = scratch("directive-parse");
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(ws.join(".napl")).unwrap();
    write(
        &ws.join("crates/base/base.napl"),
        "---\nmodule: base\ndeps: []\ntargets: [rust]\n---\nProse.\n\n::: nope\n:::\n",
    );
    let err = napl::workspace::discover_sources(&ws).expect_err("the bad directive fails discovery");
    assert_eq!(err.code, OutcomeCode::MappingIntegrity);
    assert!(err.detail.contains("crates/base/base.napl"), "{}", err.detail);
}

fn one_module(label: &str) -> (Scratch, PathBuf) {
    let scratch = scratch(label);
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(ws.join(".napl")).unwrap();
    napl_source(&ws, "base", &[], "Expose a greeting.");
    (scratch, ws)
}

fn valid_attribution(scratch: &Scratch) -> PathBuf {
    let path = scratch.root.join("attribution.yaml");
    write(
        &path,
        "module: base\ntarget: rust\nentries:\n  - promptLines:\n      - 1\n      - 1\n    file: crates/base/src/api.rs\n    lines:\n      - 1\n      - 1\n    note: greet\n",
    );
    path
}

#[test]
fn add_stages_a_valid_candidate_and_commit_installs_it() {
    let (scratch, ws) = one_module("add-commit");
    let candidate = rust_candidate(&scratch, "base", "base", "pub fn greet() {}\n");
    let attribution = valid_attribution(&scratch);

    // add stages...
    let staged = napl_json(
        &ws,
        &[
            "add",
            &display(&candidate),
            "--module",
            "base",
            "--attribution",
            &display(&attribution),
        ],
    );
    assert_eq!(staged["outcome"], json!("staged"));
    let record = staged["record"].as_str().expect("add names its record");

    // ...and commit --staged installs.
    let result = napl(&ws, &["commit", "--staged", record]);
    assert_eq!(result.exit_code, 0, "{}", String::from_utf8_lossy(&result.stdout));
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("success"));
    assert_eq!(payload["attribution"], json!("fresh"));
    assert_eq!(
        common::read(&ws.join("crates/base/src/api.rs")),
        "pub fn greet() {}\n"
    );
}

/// A module's first add has no committed map to transport, and it demands no
/// hand-authored one either: it stages the trivial whole map. This used to fail
/// loudly, and the amendment repealed exactly that, because `--no-verify` should
/// never be what gets a cold workspace to its first verified commit.
#[test]
fn a_first_add_without_an_attribution_update_stages_the_whole_map() {
    let (scratch, ws) = one_module("add-noattr");
    let candidate = rust_candidate(&scratch, "base", "base", "pub fn greet() {}\n");
    let result = napl(&ws, &["add", &display(&candidate), "--module", "base"]);
    assert_eq!(
        result.exit_code,
        0,
        "a first add stages: {}",
        String::from_utf8_lossy(&result.stdout)
    );
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("staged"));

    let record = payload["record"].as_str().expect("add names its record");
    let map = common::read(&ws.join(record).join("attribution.yaml"));
    assert!(
        map.contains("promptLines: whole") && map.contains("lines: whole"),
        "the first map is recorded as whole claims, not as transcribed numbers: {map}"
    );

    let result = napl(&ws, &["commit", "--staged", record]);
    assert_eq!(result.exit_code, 0, "{}", String::from_utf8_lossy(&result.stdout));
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("success"));
    assert_eq!(payload["attribution"], json!("fresh"));
}

#[test]
fn the_add_commit_flow_drives_the_cli_end_to_end() {
    let (scratch, ws) = one_module("add-e2e");
    let candidate = rust_candidate(&scratch, "base", "base", "pub fn greet() {}\n");
    let attribution = valid_attribution(&scratch);
    let result = add_then_commit(&ws, "base", &candidate, Some(&attribution));
    assert_eq!(result.exit_code, 0, "{}", String::from_utf8_lossy(&result.stdout));
}

#[test]
fn status_module_reports_an_invariant_plan() {
    let (_scratch, ws) = one_module("plan");
    let plan = napl_json(&ws, &["status", "--module", "base"]);
    assert_eq!(plan["module"], json!("base"));
    let body = &plan["plan"];
    for field in ["ownedGlobs", "placementRoot", "receiptRequirements", "wave"] {
        assert!(body.get(field).is_some(), "plan is missing {field}: {plan}");
    }
    assert_eq!(body["placementRoot"], json!("crates/base"));
    assert_eq!(body["ownedGlobs"], json!(["crates/base/src/**"]));
    // Candidate-dependent facts belong to add, never the plan.
    assert!(plan.get("inputKey").is_none(), "no candidate-dependent field");
    assert!(body.get("inputKey").is_none());
}
