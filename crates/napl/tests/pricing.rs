//! `napl cost` over verb-staged records, and the usage-proxy log validator.
//! These prove the pricing vectors the napl prompt pins for contract 4: an edit
//! prices the way a generation prices, a window that cannot be read prices
//! `unavailable` and says why, an unpriced model prices `unknown`, and the same
//! receipts, log, and table produce the same bytes twice.

mod common;

use std::path::{Path, PathBuf};

use common::{display, napl, napl_json, scratch, write, Scratch};
use napl::evidence::{
    evidence_report, validate_evidence, EvidenceItem, EvidenceOutcome, USAGE_PROXY_JSONL,
};
use serde_json::{json, Value};

const LOG: &str = ".napl/usage-proxy.jsonl";

/// One canonical usage-proxy log line, keys sorted exactly as the proxy writes
/// them so the validator's canonicity check holds.
fn log_line(session: &str, model: &str, request: &str, input: u64, output: u64) -> String {
    format!(
        "{{\"endpoint\":\"/v1/messages\",\"model\":\"{model}\",\"requestId\":\"{request}\",\"session\":\"{session}\",\"status\":200,\"timestamp\":\"2026-07-29T00:00:0{}Z\",\"usage\":{{\"input_tokens\":{input},\"output_tokens\":{output}}}}}",
        request.len() % 10
    )
}

/// A workspace holding nothing but a records directory and a log: cost is a pure
/// read over an explicit receipt set, so it needs no committed state.
fn workspace_with_log(label: &str, lines: &[String]) -> (Scratch, PathBuf) {
    let scratch = scratch(label);
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(ws.join(".napl")).expect("the records directory exists");
    let mut body = lines.join("\n");
    if !body.is_empty() {
        body.push('\n');
    }
    write(&ws.join(LOG), &body);
    (scratch, ws)
}

/// A receipt file reporting a total, the way a generation reports one.
fn generation_receipt(ws: &Path, name: &str, model: &str, input: u64, output: u64) -> PathBuf {
    receipt_file(
        ws,
        name,
        json!({ "input": input, "model": model, "output": output }),
    )
}

/// A receipt file reporting a session window, the way a capture verb reports one.
fn window_receipt(ws: &Path, name: &str, session: &str, start: u64, end: u64) -> PathBuf {
    receipt_file(
        ws,
        name,
        json!({
            "window": {
                "lineEnd": end,
                "lineStart": start,
                "logPath": LOG,
                "mediaType": USAGE_PROXY_JSONL,
                "session": session,
            }
        }),
    )
}

fn receipt_file(ws: &Path, name: &str, usage: Value) -> PathBuf {
    let path = ws.join(format!("{name}.json"));
    let body = json!({
        "module": "base",
        "receiptVersion": 1,
        "reported": { "usage": usage },
        "target": "rust",
    });
    write(&path, &format!("{}\n", serde_json::to_string(&body).unwrap()));
    path
}

/// Run `napl cost` over a set of receipt files.
fn cost_over(ws: &Path, receipts: &[PathBuf]) -> Value {
    let mut args: Vec<String> = vec!["cost".to_string()];
    for receipt in receipts {
        args.push("--file".to_string());
        args.push(display(receipt));
    }
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    napl_json(ws, &borrowed)
}

fn rows(report: &Value) -> &Vec<Value> {
    report["lines"].as_array().expect("the report lists lines")
}

#[test]
fn a_cost_report_over_a_receipt_set_containing_verb_staged_records_includes_the_edits() {
    let (_scratch, ws) = workspace_with_log(
        "cost-verb-staged",
        &[
            log_line("s1", "claude-opus-4-8", "req-1", 1_000_000, 0),
            log_line("s1", "claude-opus-4-8", "req-22", 1_000_000, 0),
        ],
    );
    let generation = generation_receipt(&ws, "generation", "claude-sonnet-4-5", 1_000_000, 1_000_000);
    let edit = window_receipt(&ws, "edit", "s1", 1, 2);
    let report = cost_over(&ws, &[generation, edit]);

    assert_eq!(rows(&report).len(), 2, "{report}");
    let priced: Vec<&Value> = rows(&report)
        .iter()
        .filter(|row| row["costUsd"] != json!("unavailable") && row["costUsd"] != json!("unknown"))
        .collect();
    assert_eq!(priced.len(), 2, "both rows price: {report}");
    let edit_row = rows(&report)
        .iter()
        .find(|row| row["model"] == json!("claude-opus-4-8"))
        .expect("the edit row is present");
    assert_eq!(edit_row["costUsd"], json!("30"), "{report}");
    assert_eq!(edit_row["tokens"]["input"], json!(2_000_000));
    assert_eq!(report["pricing"]["source"], json!("napl-store"));
    assert_eq!(report["totals"]["pricedUsd"], json!("48"), "{report}");
    assert_eq!(report["totals"]["unavailableLines"], json!(0));
    assert_eq!(report["totals"]["unknownModelLines"], json!(0));
}

#[test]
fn an_edit_without_a_window_and_a_window_with_missing_log_lines_both_price_unavailable_naming_why() {
    let (_scratch, ws) = workspace_with_log(
        "cost-unavailable",
        &[log_line("s1", "claude-opus-4-8", "req-1", 1_000, 10)],
    );
    let without = receipt_file(&ws, "without", json!("unavailable"));
    let missing = window_receipt(&ws, "missing", "s9", 4, 5);
    let report = cost_over(&ws, &[without, missing]);

    assert_eq!(rows(&report).len(), 2, "{report}");
    assert_eq!(report["totals"]["unavailableLines"], json!(2), "{report}");
    for row in rows(&report) {
        assert_eq!(row["costUsd"], json!("unavailable"), "{row}");
        let reason = row["reason"].as_str().expect("every row names its reason");
        assert!(!reason.is_empty(), "{row}");
    }
    let reasons: Vec<&str> = rows(&report)
        .iter()
        .map(|row| row["reason"].as_str().unwrap())
        .collect();
    assert!(
        reasons.iter().any(|reason| reason.contains("no usage")),
        "{reasons:?}"
    );
    assert!(
        reasons.iter().any(|reason| reason.contains("s9")),
        "{reasons:?}"
    );
    assert!(
        rows(&report).iter().all(|row| row["costUsd"] != json!("0")),
        "no row is silently zero: {report}"
    );
}

#[test]
fn a_model_absent_from_the_pricing_table_prices_unknown_never_zero() {
    let (_scratch, ws) = workspace_with_log(
        "cost-unknown-model",
        &[log_line("s1", "some-other-model", "req-1", 1_000, 10)],
    );
    let edit = window_receipt(&ws, "edit", "s1", 1, 1);
    let report = cost_over(&ws, &[edit]);

    assert_eq!(rows(&report).len(), 1, "{report}");
    assert_eq!(rows(&report)[0]["costUsd"], json!("unknown"), "{report}");
    assert_eq!(report["totals"]["unknownModelLines"], json!(1));
    assert!(
        rows(&report)[0]["reason"]
            .as_str()
            .expect("the row names its reason")
            .contains("some-other-model"),
        "{report}"
    );
    assert!(rows(&report)[0]["costUsd"] != json!("0"), "{report}");
}

#[test]
fn cost_reports_are_byte_identical_across_runs_over_the_same_receipts_log_and_table() {
    let (_scratch, ws) = workspace_with_log(
        "cost-byte-identical",
        &[
            log_line("s1", "claude-opus-4-8", "req-1", 1_000, 10),
            log_line("s1", "claude-sonnet-4-5", "req-22", 2_000, 20),
        ],
    );
    let generation = generation_receipt(&ws, "generation", "claude-opus-4-8", 1_000, 100);
    let edit = window_receipt(&ws, "edit", "s1", 1, 2);
    let files = [display(&generation), display(&edit)];
    let args = [
        "cost",
        "--file",
        files[0].as_str(),
        "--file",
        files[1].as_str(),
    ];

    let first = napl(&ws, &args);
    let second = napl(&ws, &args);
    assert_eq!(first.exit_code, 0);
    assert_eq!(
        first.stdout,
        second.stdout,
        "{}",
        String::from_utf8_lossy(&first.stdout)
    );
}

#[test]
fn cost_session_reports_one_sessions_calls_directly_from_the_log() {
    let (_scratch, ws) = workspace_with_log(
        "cost-session",
        &[
            log_line("s1", "claude-opus-4-8", "req-1", 1_000_000, 0),
            log_line("s2", "claude-opus-4-8", "req-22", 5_000_000, 0),
            log_line("s1", "claude-opus-4-8", "req-333", 1_000_000, 0),
        ],
    );
    let report = napl_json(&ws, &["cost", "--session", "s1"]);

    assert_eq!(rows(&report).len(), 2, "{report}");
    assert!(
        rows(&report).iter().all(|row| row["module"] == json!("s1")),
        "{report}"
    );
    for row in rows(&report) {
        assert_eq!(row["costUsd"], json!("15"), "{row}");
        assert_eq!(row["tokens"]["input"], json!(1_000_000), "{row}");
    }
    assert_eq!(report["totals"]["pricedUsd"], json!("30"), "{report}");
}

#[test]
fn a_proxy_log_line_failing_the_shape_validates_invalid_and_stays_visible_as_failed() {
    let good = log_line("s1", "claude-opus-4-8", "req-1", 1_000, 10);
    let valid = EvidenceItem {
        media_type: USAGE_PROXY_JSONL.to_string(),
        body: format!("{good}\n"),
    };
    assert_eq!(validate_evidence(&valid), EvidenceOutcome::Validated);

    let malformed = EvidenceItem {
        media_type: USAGE_PROXY_JSONL.to_string(),
        body: format!("{good}\n{{\"session\":\"s1\"}}\n"),
    };
    assert_eq!(validate_evidence(&malformed), EvidenceOutcome::Invalid);

    let negative = EvidenceItem {
        media_type: USAGE_PROXY_JSONL.to_string(),
        body: log_line("s1", "claude-opus-4-8", "req-1", 1_000, 10)
            .replace("\"output_tokens\":10", "\"output_tokens\":-1"),
    };
    assert_eq!(validate_evidence(&negative), EvidenceOutcome::Invalid);

    let report = evidence_report(&[(malformed.clone(), EvidenceOutcome::Invalid)]);
    assert_eq!(report["items"][0]["outcome"], json!("invalid"));
    assert_eq!(report["items"][0]["mediaType"], json!(USAGE_PROXY_JSONL));
    assert!(
        report["registeredMediaTypes"]
            .as_array()
            .expect("the registry is listed")
            .contains(&json!(USAGE_PROXY_JSONL)),
        "{report}"
    );
}
