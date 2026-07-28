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
use crate::porcelain::committed_manifest;
use crate::workspace::{discover_sources, scan_candidate, write_file};

/// Build the receipt a producer would submit for a candidate directory.
pub fn draft_receipt(
    workspace: &Path,
    target_name: &str,
    module: &str,
    candidate_dir: &Path,
) -> Result<Value> {
    builtin_target(target_name)?;
    let store = disk::open(workspace);
    let head = store.head()?;
    let sources = discover_sources(workspace)?;
    let slice = slice_at(&store, &sources, target_name, module, head.as_deref())?;
    let candidate = ingest(&scan_candidate(candidate_dir)?, default_limits())?;
    let entries: Vec<Value> = candidate
        .manifest
        .iter()
        .map(|(path, hash)| json!({ "hash": hash, "path": path }))
        .collect();

    Ok(json!({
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
    let staging = store.root.join("tmp").join(format!("fix-{module}"));
    if staging.exists() {
        std::fs::remove_dir_all(&staging).map_err(|e| disk::io(&staging, &e))?;
    }
    let committed = committed_manifest(&store, target)?;
    let root = placement_root(declared);
    let owned: BTreeMap<&String, &String> = committed
        .iter()
        .filter(|(path, _)| path.starts_with(&format!("{root}/")))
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

    let receipt = draft_receipt(workspace, target, module, &staging)?;
    let receipt_path = store.root.join("tmp").join(format!("fix-{module}.json"));
    write_file(
        &receipt_path,
        &crate::canon::canonical_bytes(&receipt),
    )?;

    let report = commit(workspace, &receipt_path, &staging);
    if report.outcome != OutcomeCode::Success {
        // A rejected fix leaves the source exactly as it was found.
        write_file(&source_path, original.as_bytes())?;
    }
    Ok(report)
}
