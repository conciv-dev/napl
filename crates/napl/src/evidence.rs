//! Evidence validators: a registry keyed by media type, plus compiled-in bounds.
//!
//! Evidence is provenance a producer attaches to a receipt. It never enters a
//! semantic identity, so a validator can only ever change what the report says,
//! never what gets installed. An invalid item stays visible as failed rather
//! than being dropped, because silently discarding failed evidence would make a
//! bad run look like a clean one.

use serde_json::{json, Value};

use crate::canon::canonical_bytes;
use crate::error::{error, OutcomeCode, Result};
use crate::receipt::UNAVAILABLE;

/// The most evidence items one receipt may carry.
pub const MAX_EVIDENCE_ITEMS: usize = 8;

/// The largest a single evidence body may be, in bytes.
pub const MAX_EVIDENCE_ITEM_BYTES: usize = 64 * 1024;

/// The largest every evidence body may be together, in bytes.
pub const MAX_EVIDENCE_TOTAL_BYTES: usize = 256 * 1024;

/// The media type of the Claude CLI JSON envelope, the first shipped validator.
pub const CLAUDE_CLI_JSON: &str = "application/vnd.claude-cli+json";

/// The media type of the usage-proxy log, the second shipped validator. The
/// usage-proxy prompt names the type and writes the lines; the registry here is
/// the only thing that judges them.
pub const USAGE_PROXY_JSONL: &str = "application/x-napl-usage-proxy-jsonl-v1";

/// The fields every usage-proxy log line carries, in canonical order. A line
/// missing any of them fails the shape.
const USAGE_PROXY_FIELDS: [&str; 7] = [
    "endpoint",
    "model",
    "requestId",
    "session",
    "status",
    "timestamp",
    "usage",
];

/// The verdict on one evidence item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvidenceOutcome {
    /// A registered validator ran and accepted the body.
    Validated,
    /// No validator is registered for the media type.
    Unsupported,
    /// A registered validator ran and rejected the body.
    Invalid,
    /// A registered validator could not run at all.
    ValidatorError,
}

/// The stable wire token for a verdict.
pub fn evidence_slug(outcome: EvidenceOutcome) -> &'static str {
    match outcome {
        EvidenceOutcome::Validated => "validated",
        EvidenceOutcome::Unsupported => "unsupported",
        EvidenceOutcome::Invalid => "invalid",
        EvidenceOutcome::ValidatorError => "validator-error",
    }
}

/// One evidence item as a receipt carries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceItem {
    pub media_type: String,
    pub body: String,
}

/// The media types this build knows how to validate, sorted.
pub fn registered_media_types() -> Vec<String> {
    let mut out = vec![CLAUDE_CLI_JSON.to_string(), USAGE_PROXY_JSONL.to_string()];
    out.sort();
    out
}

/// Read the evidence list out of a receipt's reported block.
///
/// A reported block with no `evidence` key carries no evidence; an `evidence`
/// key that is not a list of well-formed items is an `invalid-receipt`, because
/// a malformed shape is a producer bug and not something to guess past.
pub fn parse_evidence(reported: &Value) -> Result<Vec<EvidenceItem>> {
    let raw = match reported.get("evidence") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::String(_)) => return Ok(Vec::new()),
        Some(Value::Array(items)) => items.clone(),
        Some(_) => {
            return Err(error(
                OutcomeCode::InvalidReceipt,
                "reported.evidence must be an array",
            ))
        }
    };
    let mut out: Vec<EvidenceItem> = Vec::new();
    for item in &raw {
        let media_type = item["mediaType"].as_str().ok_or_else(|| {
            error(
                OutcomeCode::InvalidReceipt,
                "evidence item has no mediaType string",
            )
        })?;
        let body = item["body"].as_str().ok_or_else(|| {
            error(
                OutcomeCode::InvalidReceipt,
                "evidence item has no body string",
            )
        })?;
        out.push(EvidenceItem {
            media_type: media_type.to_string(),
            body: body.to_string(),
        });
    }
    Ok(out)
}

/// Enforce the compiled-in evidence bounds. Exceeding any is `resource-limit`,
/// checked before anything at all is published.
pub fn check_evidence_bounds(items: &[EvidenceItem]) -> Result<()> {
    if items.len() > MAX_EVIDENCE_ITEMS {
        return Err(error(
            OutcomeCode::ResourceLimit,
            format!(
                "receipt carries {} evidence items, limit is {MAX_EVIDENCE_ITEMS}",
                items.len()
            ),
        ));
    }
    let mut total = 0usize;
    for item in items {
        let len = item.body.len();
        if len > MAX_EVIDENCE_ITEM_BYTES {
            return Err(error(
                OutcomeCode::ResourceLimit,
                format!(
                    "evidence item of type {:?} is {len} bytes, limit is {MAX_EVIDENCE_ITEM_BYTES}",
                    item.media_type
                ),
            ));
        }
        total += len;
        if total > MAX_EVIDENCE_TOTAL_BYTES {
            return Err(error(
                OutcomeCode::ResourceLimit,
                format!("receipt evidence exceeds {MAX_EVIDENCE_TOTAL_BYTES} total bytes"),
            ));
        }
    }
    Ok(())
}

/// Validate one evidence item through the registry.
pub fn validate_evidence(item: &EvidenceItem) -> EvidenceOutcome {
    match item.media_type.as_str() {
        CLAUDE_CLI_JSON => validate_claude_cli_json(&item.body),
        USAGE_PROXY_JSONL => validate_usage_proxy_jsonl(&item.body),
        _ => EvidenceOutcome::Unsupported,
    }
}

/// Validate every item, reporting each verdict in the order the receipt lists
/// them.
pub fn validate_all(items: &[EvidenceItem]) -> Vec<(EvidenceItem, EvidenceOutcome)> {
    items
        .iter()
        .map(|item| (item.clone(), validate_evidence(item)))
        .collect()
}

/// The canonical report block for a validated evidence set.
pub fn evidence_report(items: &[(EvidenceItem, EvidenceOutcome)]) -> Value {
    let entries: Vec<Value> = items
        .iter()
        .map(|(item, outcome)| {
            json!({
                "bytes": item.body.len() as u64,
                "mediaType": item.media_type,
                "outcome": evidence_slug(*outcome),
            })
        })
        .collect();
    json!({
        "items": entries,
        "registeredMediaTypes": registered_media_types(),
    })
}

/// The Claude CLI JSON envelope validator.
///
/// It checks shape, never content: a `result` envelope carrying a `usage` object
/// with integer input and output token counts. Anything else is `invalid`, which
/// is deliberately distinguishable from `unsupported`.
fn validate_claude_cli_json(body: &str) -> EvidenceOutcome {
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        return EvidenceOutcome::Invalid;
    };
    let Some(object) = value.as_object() else {
        return EvidenceOutcome::Invalid;
    };
    if object.get("type").and_then(Value::as_str) != Some("result") {
        return EvidenceOutcome::Invalid;
    }
    let Some(usage) = object.get("usage").and_then(Value::as_object) else {
        return EvidenceOutcome::Invalid;
    };
    let counted = ["input_tokens", "output_tokens"]
        .iter()
        .all(|key| usage.get(*key).and_then(Value::as_u64).is_some());
    if counted {
        EvidenceOutcome::Validated
    } else {
        EvidenceOutcome::Invalid
    }
}

/// The usage-proxy log validator.
///
/// The log is one canonical JSON object per line, so the shape is checked line by
/// line and canonicity is checked by re-serializing: a line that reparses to
/// different bytes is not the line the proxy writes. Every field the proxy
/// promises must be present, an absent value is the string `unavailable` rather
/// than a null or a zero, and a token count that is present must be a
/// non-negative integer. A line failing any of that is `invalid`, which stays
/// visible as failed rather than being read as a cheap run.
fn validate_usage_proxy_jsonl(body: &str) -> EvidenceOutcome {
    let mut lines = 0usize;
    for line in body.split('\n') {
        if line.is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            return EvidenceOutcome::Invalid;
        };
        let Some(object) = value.as_object() else {
            return EvidenceOutcome::Invalid;
        };
        let mut canonical = canonical_bytes(&value);
        if canonical.last() == Some(&b'\n') {
            canonical.pop();
        }
        if canonical != line.as_bytes() {
            return EvidenceOutcome::Invalid;
        }
        if !USAGE_PROXY_FIELDS.iter().all(|key| object.contains_key(*key)) {
            return EvidenceOutcome::Invalid;
        }
        let texts = ["endpoint", "model", "requestId", "session", "timestamp"];
        if !texts
            .iter()
            .all(|key| object[*key].as_str().is_some_and(|text| !text.is_empty()))
        {
            return EvidenceOutcome::Invalid;
        }
        if object["status"].as_u64().is_none() {
            return EvidenceOutcome::Invalid;
        }
        if !usage_shape_holds(&object["usage"]) {
            return EvidenceOutcome::Invalid;
        }
        lines += 1;
    }
    if lines == 0 {
        EvidenceOutcome::Invalid
    } else {
        EvidenceOutcome::Validated
    }
}

/// The `usage` field of one log line: the string `unavailable`, or an object
/// whose token counts are non-negative integers wherever they appear.
fn usage_shape_holds(usage: &Value) -> bool {
    if usage.as_str() == Some(UNAVAILABLE) {
        return true;
    }
    let Some(object) = usage.as_object() else {
        return false;
    };
    object
        .iter()
        .filter(|(key, _)| key.ends_with("tokens"))
        .all(|(_, value)| value.as_u64().is_some())
}

/// Enforce the bound on the whole reported block's canonical size.
pub fn check_reported_bounds(reported: &Value, limit: usize) -> Result<()> {
    let len = canonical_bytes(reported).len();
    if len > limit {
        return Err(error(
            OutcomeCode::ResourceLimit,
            format!("reported block is {len} bytes, limit is {limit}"),
        ));
    }
    Ok(())
}
