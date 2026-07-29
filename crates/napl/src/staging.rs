//! `napl add`: stage a candidate; `napl commit --staged`: install what add staged.
//!
//! Git parity is the mental model: add stages, commit installs. The staged
//! record is the internal receipt between them, never a user-facing noun. It is
//! transient coordination state, disposable litter by the git-state law: never
//! promoted to history, safely deletable, and re-creatable by re-running add.
//! Add ingests the candidate into an immutable staged copy and every later step
//! reads that copy, so tampering with the original candidate directory after add
//! cannot change what commit installs.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::attribution;
use crate::authoring::draft_receipt;
use crate::candidate::{default_limits, ingest, Candidate};
use crate::commit::{commit_with_mode, AttributionMode, CommitReport};
use crate::disk;
use crate::error::{error, error_payload, OutcomeCode, Result};
use crate::target::{builtin_target, placement_root};
use crate::transaction::check_candidate_shape;
use crate::workspace::{discover_sources, scan_candidate, write_file};

/// The disposable staging area for `add`, workspace-relative.
pub const STAGING_DIR: &str = ".napl/staging";

/// Stage a candidate: ingest, validate against the slice and the attribution
/// map, attach usage evidence, and write the staged record. Validation failures
/// surface here with the same outcome classes commit uses.
pub fn add(
    workspace: &Path,
    target_name: &str,
    module: &str,
    candidate_dir: &Path,
    attribution_path: Option<&Path>,
    usage_path: Option<&Path>,
    no_verify: bool,
) -> Result<Value> {
    let target = builtin_target(target_name)?;
    let sources = discover_sources(workspace)?;
    let source = sources
        .iter()
        .find(|s| s.module == module)
        .ok_or_else(|| {
            error(
                OutcomeCode::MappingIntegrity,
                format!("module {module:?} has no prompt file in the workspace"),
            )
        })?;
    let root = placement_root(source);

    // Ingest once into immutable bytes; every later step reads these, never the
    // candidate directory again.
    let candidate = ingest(&scan_candidate(candidate_dir)?, default_limits())?;
    check_candidate_shape(&target, &root, &candidate)?;

    // Build the internal receipt against the module's slice at the current head,
    // folding validated usage evidence when supplied.
    let receipt = draft_receipt(workspace, target_name, module, candidate_dir, usage_path)?;

    // Prove the attribution update, or refuse to stage without one. The escape
    // hatch stages anyway and records the attribution stale on install.
    let attribution_bytes = validate_attribution(
        &target,
        &root,
        module,
        &candidate,
        source.normalized_body.lines().count() as u32,
        attribution_path,
        no_verify,
    )?;

    // Write the staged record: a content-addressed, re-creatable directory of
    // the ingested candidate copy, the receipt, and the attribution map.
    let record_dir = record_dir(workspace, module, &candidate.tree_hash);
    if record_dir.exists() {
        std::fs::remove_dir_all(&record_dir).map_err(|e| disk::io(&record_dir, &e))?;
    }
    for (path, bytes) in &candidate.files {
        write_file(&record_dir.join("candidate").join(path), bytes)?;
    }
    write_file(
        &record_dir.join("receipt.json"),
        &crate::canon::canonical_bytes(&receipt),
    )?;
    let attribution_present = match &attribution_bytes {
        Some(bytes) => {
            write_file(&record_dir.join("attribution.yaml"), bytes)?;
            true
        }
        None => false,
    };
    write_record(
        &record_dir,
        module,
        target_name,
        &candidate.tree_hash,
        attribution_present,
        if no_verify {
            AttributionMode::Escape
        } else {
            AttributionMode::Prove
        },
    )?;

    Ok(json!({
        "contractVersion": crate::version::CONTRACT_VERSION,
        "module": module,
        "outcome": "staged",
        "record": display_path(workspace, &record_dir),
        "target": target_name,
    }))
}

/// The wire spelling of an attribution mode on a staged record.
pub fn mode_slug(mode: AttributionMode) -> &'static str {
    match mode {
        AttributionMode::Prove => "prove",
        AttributionMode::PreProven => "pre-proven",
        AttributionMode::Escape => "escape",
    }
}

/// Write the staged record's metadata: what commit needs to find the pieces and
/// to know how the attribution update was meant to be judged.
///
/// The mode rides the record rather than the command line so that a staged
/// record commits the same way whoever picks it up. A record written before
/// modes existed carries only `noVerify` and reads as `escape` or `prove`.
pub fn write_record(
    record_dir: &Path,
    module: &str,
    target_name: &str,
    tree_hash: &str,
    attribution_present: bool,
    mode: AttributionMode,
) -> Result<()> {
    let record = json!({
        "attribution": attribution_present,
        "candidateTreeHash": tree_hash,
        "mode": mode_slug(mode),
        "module": module,
        "noVerify": mode == AttributionMode::Escape,
        "receiptVersion": crate::receipt::RECEIPT_VERSION,
        "target": target_name,
    });
    write_file(
        &record_dir.join("record.json"),
        &crate::canon::canonical_bytes(&record),
    )
}

/// The workspace-relative directory a staged record for one candidate lives in.
pub fn record_dir(workspace: &Path, module: &str, tree_hash: &str) -> PathBuf {
    workspace.join(STAGING_DIR).join(format!(
        "{}-{}",
        crate::paths::encode_name(module),
        &tree_hash[..16]
    ))
}

/// The workspace-relative spelling of a path, the form `add` reports and
/// `commit --staged` accepts.
pub fn relative_record(workspace: &Path, path: &Path) -> String {
    display_path(workspace, path)
}

/// Read, parse, and validate the attribution map the candidate carries, or
/// refuse the stage when one is required and missing.
fn validate_attribution(
    target: &crate::target::TargetDef,
    root: &str,
    module: &str,
    candidate: &Candidate,
    body_lines: u32,
    attribution_path: Option<&Path>,
    no_verify: bool,
) -> Result<Option<Vec<u8>>> {
    let Some(path) = attribution_path else {
        if no_verify {
            return Ok(None);
        }
        return Err(error(
            OutcomeCode::InvalidCandidate,
            format!(
                "add of module {module:?} carries no attribution update; supply --attribution <file> or --no-verify"
            ),
        ));
    };
    let bytes = std::fs::read(path).map_err(|e| disk::io(path, &e))?;
    if !no_verify {
        let text = String::from_utf8(bytes.clone()).map_err(|_| {
            error(
                OutcomeCode::InvalidCandidate,
                "attribution update is not valid UTF-8",
            )
        })?;
        let map = attribution::parse(&text).ok_or_else(|| {
            error(
                OutcomeCode::InvalidCandidate,
                "attribution update is not a parseable record",
            )
        })?;
        attribution::validate(target, root, module, &candidate.files, body_lines, &map)?;
    }
    Ok(Some(bytes))
}

/// Install what add staged: read the staged record and run the one guarded
/// commit over the immutable staged copy.
pub fn commit_staged(workspace: &Path, record: &Path) -> CommitReport {
    match resolve(record) {
        Ok((receipt_path, candidate_dir, attribution_path, mode)) => commit_with_mode(
            workspace,
            &receipt_path,
            &candidate_dir,
            attribution_path.as_deref(),
            mode,
        ),
        Err(err) => CommitReport {
            outcome: err.code,
            payload: error_payload(&err, false, false),
        },
    }
}

fn resolve(record: &Path) -> Result<(PathBuf, PathBuf, Option<PathBuf>, AttributionMode)> {
    let record_dir = if record.join("record.json").is_file() {
        record.to_path_buf()
    } else if record.file_name().and_then(|n| n.to_str()) == Some("record.json") {
        record
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    } else {
        return Err(error(
            OutcomeCode::InvalidReceipt,
            format!("no staged record at {}", record.display()),
        ));
    };
    let bytes = std::fs::read(record_dir.join("record.json"))
        .map_err(|e| disk::io(&record_dir.join("record.json"), &e))?;
    let meta: Value = serde_json::from_slice(&bytes).map_err(|e| {
        error(
            OutcomeCode::InvalidReceipt,
            format!("staged record is not JSON: {e}"),
        )
    })?;
    let no_verify = meta["noVerify"].as_bool().unwrap_or(false);
    let mode = match meta["mode"].as_str() {
        Some("pre-proven") => AttributionMode::PreProven,
        Some("escape") => AttributionMode::Escape,
        Some("prove") => AttributionMode::Prove,
        // A record written before modes existed says only whether it escaped.
        _ if no_verify => AttributionMode::Escape,
        _ => AttributionMode::Prove,
    };
    let attribution_path = if meta["attribution"].as_bool().unwrap_or(false) {
        Some(record_dir.join("attribution.yaml"))
    } else {
        None
    };
    Ok((
        record_dir.join("receipt.json"),
        record_dir.join("candidate"),
        attribution_path,
        mode,
    ))
}

fn display_path(workspace: &Path, path: &Path) -> String {
    path.strip_prefix(workspace)
        .map(|rest| rest.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| path.to_string_lossy().into_owned())
}
