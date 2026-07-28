//! Receipts: what a producer reports, and what the compiler refuses to believe.
//!
//! A receipt states the identities its work was generated against and the output
//! it produced. Every one of those is independently recomputed at commit. The
//! optional reported fields — producer identity, usage, gate observations,
//! notes, evidence — are provenance: they are recorded, they never enter the
//! semantic identity a transition is named by, and when absent they read as
//! `unavailable` rather than as zero.

use std::collections::BTreeMap;

use napl_store::store_hash::ObjectKind;
use serde_json::{json, Value};

use crate::canon::{is_object_name, json_hash, parse_json};
use crate::error::{error, OutcomeCode, Result};
use crate::evidence::{check_evidence_bounds, check_reported_bounds, parse_evidence, EvidenceItem};

/// The receipt schema version this build accepts.
pub const RECEIPT_VERSION: u32 = 1;

/// Largest canonical size the optional reported block may occupy.
pub const MAX_REPORTED_BYTES: usize = 512 * 1024;

/// The value recorded for telemetry a producer did not report.
pub const UNAVAILABLE: &str = "unavailable";

/// A parsed and structurally valid receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub receipt_version: u32,
    pub module: String,
    pub target: String,
    pub input_key: String,
    pub base_state_key: String,
    pub slice_hash: String,
    pub base_workspace_hash: String,
    pub base_store_snapshot: Option<String>,
    pub candidate_tree_hash: String,
    pub output_manifest: BTreeMap<String, String>,
    /// Provenance only: never hashed into a semantic identity.
    pub reported: Value,
    /// The evidence items the reported block carries, already bounds-checked.
    pub evidence: Vec<EvidenceItem>,
}

/// Parse a receipt from JSON bytes.
pub fn parse_receipt(bytes: &[u8]) -> Result<Receipt> {
    let value = parse_json(bytes, "receipt", OutcomeCode::InvalidReceipt)?;
    let bad = |why: String| error(OutcomeCode::InvalidReceipt, why);

    let version = value["receiptVersion"]
        .as_u64()
        .ok_or_else(|| bad("receipt has no numeric receiptVersion".into()))?;
    if version != u64::from(RECEIPT_VERSION) {
        return Err(error(
            OutcomeCode::UnsupportedVersion,
            format!("receiptVersion {version} is not {RECEIPT_VERSION}"),
        ));
    }

    let text = |name: &str| -> Result<String> {
        value[name]
            .as_str()
            .map(str::to_string)
            .ok_or_else(|| bad(format!("receipt field {name:?} is missing or not a string")))
    };
    let identity = |name: &str| -> Result<String> {
        let raw = text(name)?;
        if is_object_name(&raw) {
            Ok(raw)
        } else {
            Err(bad(format!("receipt field {name:?} is not an object name")))
        }
    };

    let base_store_snapshot = match &value["baseStoreSnapshot"] {
        Value::Null => None,
        Value::String(s) if is_object_name(s) => Some(s.clone()),
        _ => return Err(bad("baseStoreSnapshot must be null or an object name".into())),
    };

    let entries = value["outputManifest"]
        .as_array()
        .ok_or_else(|| bad("receipt has no outputManifest array".into()))?;
    let mut output_manifest: BTreeMap<String, String> = BTreeMap::new();
    for entry in entries {
        let path = entry["path"]
            .as_str()
            .ok_or_else(|| bad("outputManifest entry has no path".into()))?;
        let hash = entry["hash"]
            .as_str()
            .filter(|h| is_object_name(h))
            .ok_or_else(|| bad(format!("outputManifest entry {path:?} has no blob hash")))?;
        if output_manifest
            .insert(path.to_string(), hash.to_string())
            .is_some()
        {
            return Err(bad(format!("outputManifest lists {path:?} twice")));
        }
    }

    // Bounds are enforced before anything is published, so an oversized receipt
    // can never leave a half-written store behind.
    let evidence = parse_evidence(&value["reported"])?;
    check_evidence_bounds(&evidence)?;
    let reported = normalize_reported(&value["reported"]);
    check_reported_bounds(&reported, MAX_REPORTED_BYTES)?;

    Ok(Receipt {
        receipt_version: RECEIPT_VERSION,
        module: text("module")?,
        target: text("target")?,
        input_key: identity("inputKey")?,
        base_state_key: identity("baseStateKey")?,
        slice_hash: identity("sliceHash")?,
        base_workspace_hash: identity("baseWorkspaceHash")?,
        base_store_snapshot,
        candidate_tree_hash: identity("candidateTreeHash")?,
        output_manifest,
        reported,
        evidence,
    })
}

/// Fill absent telemetry with `unavailable`; never with zero.
pub fn normalize_reported(value: &Value) -> Value {
    let pick = |name: &str| -> Value {
        match value.get(name) {
            Some(Value::Null) | None => json!(UNAVAILABLE),
            Some(found) => found.clone(),
        }
    };
    json!({
        "evidence": pick("evidence"),
        "gates": pick("gates"),
        "notes": pick("notes"),
        "producer": pick("producer"),
        "usage": pick("usage"),
    })
}

/// The semantic body of a receipt: everything the compiler recomputes, and
/// nothing a producer merely reports.
pub fn receipt_semantic_json(receipt: &Receipt) -> Value {
    let manifest: Vec<Value> = receipt
        .output_manifest
        .iter()
        .map(|(path, hash)| json!({ "hash": hash, "path": path }))
        .collect();
    json!({
        "baseStateKey": receipt.base_state_key,
        "baseStoreSnapshot": receipt.base_store_snapshot,
        "baseWorkspaceHash": receipt.base_workspace_hash,
        "candidateTreeHash": receipt.candidate_tree_hash,
        "contractVersion": crate::version::CONTRACT_VERSION,
        "inputKey": receipt.input_key,
        "module": receipt.module,
        "outputManifest": manifest,
        "receiptVersion": receipt.receipt_version,
        "sliceHash": receipt.slice_hash,
        "target": receipt.target,
    })
}

/// The canonical JSON body of the receipt object as it is recorded, provenance
/// included.
pub fn receipt_json(receipt: &Receipt) -> Value {
    let mut body = receipt_semantic_json(receipt)
        .as_object()
        .cloned()
        .expect("the semantic body is an object");
    body.insert("reported".into(), receipt.reported.clone());
    Value::Object(body)
}

/// The identity a transition names a receipt by.
///
/// It covers the semantic body only, so two receipts that differ solely in
/// reported telemetry name the same transition.
pub fn receipt_semantic_hash(receipt: &Receipt) -> String {
    json_hash(ObjectKind::Receipt, &receipt_semantic_json(receipt))
}

/// The content identity of the recorded receipt object, provenance included.
pub fn receipt_hash(receipt: &Receipt) -> String {
    json_hash(ObjectKind::Receipt, &receipt_json(receipt))
}

/// The reported usage, or the `unavailable` marker when the producer reported
/// none. Never a fabricated zero.
pub fn reported_usage(receipt: &Receipt) -> Value {
    receipt.reported["usage"].clone()
}
