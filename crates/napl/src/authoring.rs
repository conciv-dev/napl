//! Producer-side helpers: drafting a receipt, and the one automatic fix.
//!
//! Both are compositions of derivations that already exist. Drafting a receipt
//! invokes nothing and reports no telemetry of its own; the fix reaches the
//! store only through the guarded commit path, never around it.

use std::collections::BTreeMap;
use std::path::Path;

use crate::candidate::{default_limits, ingest};
use crate::compile::{slice_at, workspace_source_hash};
use crate::error::{error, OutcomeCode, Result};
use crate::lint::{is_auto_fixable, Finding};
use crate::receipt::RECEIPT_VERSION;
use crate::source::rewrite_deps;
use crate::store_view::{get_blob, ObjectSource};
use crate::target::{builtin_target, placement_root};
use serde_json::{json, Value};

use crate::commit::{commit, CommitReport};
use crate::disk;
use crate::evidence::{validate_evidence, EvidenceItem, EvidenceOutcome, CLAUDE_CLI_JSON};
use crate::porcelain::committed_manifest;
use crate::workspace::{discover_sources, scan_candidate, write_file};

/// Build the receipt a producer would submit for a candidate directory.
///
/// An optional reported usage envelope is folded in as provenance when supplied:
/// it is validated through the evidence registry, carried as an evidence item,
/// and mapped into the reported usage block so `napl cost` can price it. When
/// absent, the receipt reports no usage and it reads back as unavailable.
pub fn draft_receipt(
    workspace: &Path,
    target_name: &str,
    module: &str,
    candidate_dir: &Path,
    usage_path: Option<&Path>,
) -> Result<Value> {
    let candidate = ingest(&scan_candidate(candidate_dir)?, default_limits())?;
    draft_receipt_for(workspace, target_name, module, &candidate, usage_path)
}

/// The same draft against bytes already ingested.
///
/// `add` has the candidate in hand before it decides whether anything is allowed
/// to be written, and `--check` is the form where nothing is: drafting from the
/// ingested copy rather than from a directory is what lets the dry run compute
/// the entire verdict without materializing a staging directory first.
pub fn draft_receipt_for(
    workspace: &Path,
    target_name: &str,
    module: &str,
    candidate: &crate::candidate::Candidate,
    usage_path: Option<&Path>,
) -> Result<Value> {
    builtin_target(target_name)?;
    let store = disk::open(workspace);
    let head = store.head()?;
    let sources = discover_sources(workspace)?;
    let slice = slice_at(&store, &sources, target_name, module, head.as_deref())?;
    let entries: Vec<Value> = candidate
        .manifest
        .iter()
        .map(|(path, hash)| json!({ "hash": hash, "path": path }))
        .collect();

    let mut receipt = json!({
        "baseStateKey": slice.base_state_key,
        "baseStoreSnapshot": head,
        "baseWorkspaceHash": workspace_source_hash(&sources)?,
        "candidateTreeHash": candidate.tree_hash,
        "inputKey": slice.input_key,
        "module": module,
        "outputManifest": entries,
        "receiptVersion": RECEIPT_VERSION,
        "sliceHash": slice.slice_hash,
        "target": target_name,
    });
    if let Some(path) = usage_path {
        receipt["reported"] = reported_from_usage(path)?;
    }
    Ok(receipt)
}

/// Turn a Claude CLI usage envelope into a receipt's reported block.
///
/// The envelope is validated through the evidence registry first, so an
/// unrecognized or malformed one is refused rather than silently reported. The
/// validated envelope is carried as evidence and its token counts are mapped
/// into the usage shape the cost calculation reads.
fn reported_from_usage(path: &Path) -> Result<Value> {
    let bytes = std::fs::read(path).map_err(|e| disk::io(path, &e))?;
    let body = String::from_utf8(bytes).map_err(|_| {
        error(
            OutcomeCode::InvalidReceipt,
            "usage envelope is not valid UTF-8",
        )
    })?;
    let item = EvidenceItem {
        media_type: CLAUDE_CLI_JSON.to_string(),
        body: body.clone(),
    };
    if validate_evidence(&item) != EvidenceOutcome::Validated {
        return Err(error(
            OutcomeCode::InvalidReceipt,
            "usage envelope is not a valid Claude CLI JSON result envelope",
        ));
    }
    let envelope: Value = serde_json::from_str(&body).map_err(|e| {
        error(
            OutcomeCode::InvalidReceipt,
            format!("usage envelope is not JSON: {e}"),
        )
    })?;
    let usage = &envelope["usage"];
    let model = envelope["model"]
        .as_str()
        .map(str::to_string)
        .or_else(|| {
            envelope["modelUsage"]
                .as_object()
                .and_then(|models| models.keys().min().cloned())
        })
        .unwrap_or_else(|| "unknown".to_string());
    let mut mapped = serde_json::Map::new();
    mapped.insert("model".into(), json!(model));
    mapped.insert("input".into(), json!(usage["input_tokens"].as_u64().unwrap_or(0)));
    mapped.insert("output".into(), json!(usage["output_tokens"].as_u64().unwrap_or(0)));
    if let Some(read) = usage["cache_read_input_tokens"].as_u64() {
        mapped.insert("cacheRead".into(), json!(read));
    }
    if let Some(write) = usage["cache_creation_input_tokens"].as_u64() {
        mapped.insert("cacheWrite".into(), json!(write));
    }
    Ok(json!({
        "evidence": [ { "body": body, "mediaType": CLAUDE_CLI_JSON } ],
        "usage": Value::Object(mapped),
    }))
}

/// Apply one auto-fixable finding through the guarded commit path.
///
/// Dropping an unreferenced declared dependency changes the module's `inputKey`
/// and nothing else, so the candidate is the module's own committed output,
/// byte for byte. That is what makes the fix complete and mapping-safe: it can
/// only ever move an identity, never a generated line.
pub fn apply_fix(workspace: &Path, target: &str, finding: &Finding) -> Result<CommitReport> {
    if !is_auto_fixable(finding) {
        return Err(error(
            OutcomeCode::MappingIntegrity,
            "finding has no complete deterministic mapping-safe repair",
        ));
    }
    let Finding::UnusedDependency { module, dep } = finding else {
        unreachable!("only an unused dependency is auto-fixable");
    };

    let store = disk::open(workspace);
    let sources = discover_sources(workspace)?;
    let declared = sources
        .iter()
        .find(|source| &source.module == module)
        .ok_or_else(|| {
            error(
                OutcomeCode::MappingIntegrity,
                format!("module {module:?} has no source file"),
            )
        })?;
    let remaining: Vec<String> = declared
        .deps
        .iter()
        .filter(|name| *name != dep)
        .cloned()
        .collect();

    // Materialize the committed output as the candidate, then rewrite the
    // source. Order matters: the candidate must be the output that was committed
    // against the *old* source, and the commit that follows re-derives every
    // identity against the new one.
    let scratch = crate::paths::encode_name(module);
    let staging = store.root.join("tmp").join(format!("fix-{scratch}"));
    if staging.exists() {
        std::fs::remove_dir_all(&staging).map_err(|e| disk::io(&staging, &e))?;
    }
    let committed = committed_manifest(&store, target)?;
    let root = placement_root(declared);
    let owned: BTreeMap<&String, &String> = committed
        .iter()
        .filter(|(path, _)| crate::paths::is_under(path, &root))
        .collect();
    if owned.is_empty() {
        return Err(error(
            OutcomeCode::MappingIntegrity,
            format!("module {module:?} has no committed output to re-commit"),
        ));
    }
    for (path, blob) in &owned {
        write_file(&staging.join(path), &get_blob(&store, blob)?)?;
    }

    let source_path = workspace.join(&declared.path);
    let original = std::fs::read_to_string(&source_path).map_err(|e| disk::io(&source_path, &e))?;
    write_file(&source_path, rewrite_deps(&original, &remaining)?.as_bytes())?;

    let receipt = draft_receipt(workspace, target, module, &staging, None)?;
    let receipt_path = store.root.join("tmp").join(format!("fix-{scratch}.json"));
    write_file(
        &receipt_path,
        &crate::canon::canonical_bytes(&receipt),
    )?;

    // The re-commit is the module's own bytes, so the attribution it committed
    // last still holds: carry it forward to stay fresh. A module that never
    // attributed has none to carry, so the fix rides the escape hatch.
    let carried = crate::porcelain::committed_attribution_yaml(&store, target, module)?;
    let (attribution_path, no_verify) = match carried {
        Some(bytes) => {
            let path = store.root.join("tmp").join(format!("fix-{scratch}.yaml"));
            write_file(&path, &bytes)?;
            (Some(path), false)
        }
        None => (None, true),
    };

    let report = commit(
        workspace,
        &receipt_path,
        &staging,
        attribution_path.as_deref(),
        no_verify,
    );
    if report.outcome != OutcomeCode::Success {
        // A rejected fix leaves the source exactly as it was found.
        write_file(&source_path, original.as_bytes())?;
    }
    Ok(report)
}
