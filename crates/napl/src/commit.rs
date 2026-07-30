//! `napl commit`: the one guarded write path.
//!
//! The shape of this file is the contract's pipeline, in order: ingest, verify,
//! extract, derive, stage — all outside any lock — and then one bounded critical
//! section that rechecks the footprint and swaps the pointer and the directory.
//! Nothing inside the lock hashes content, and the number of steps it applies is
//! fixed before it is taken.
//!
//! Every decision it makes is the pure compiler's. This file supplies bytes and
//! performs writes.

use std::collections::BTreeMap;
use std::path::Path;

use crate::candidate::{default_limits, ingest, Candidate};
use crate::compile::{head_states, slice_at, state_of};
use crate::decision::{decide, rejection, Arriving, Head};
use crate::error::{error, error_payload, OutcomeCode, Result};
use crate::receipt::{parse_receipt, Receipt};
use crate::source::SourceModule;
use crate::store_view::{get_blob, ObjectSource};
use crate::target::{builtin_target, placement_root, TargetDef};
use crate::transaction::{
    accept, check_candidate_shape, derive_commit, intervening_write_set, success_payload,
    BuiltAttribution, DerivedCommit, PendingObject,
};
use crate::attribution;
use crate::objects::AttributionState;
use napl_store::store_txn_core::CommitMarker;
use serde_json::Value;

use crate::disk::{self, Store, POINTER_LOCK};
use crate::workspace::{apply_step, discover_sources, scan_candidate};

/// The machine-readable result of a commit attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitReport {
    pub outcome: OutcomeCode,
    pub payload: Value,
}

/// What had already reached the store when a failure occurred.
#[derive(Default, Debug, Clone, Copy)]
struct Published {
    blobs: bool,
    provenance: bool,
}

/// How a commit treats the attribution update it carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttributionMode {
    /// Prove every claim against the ingested candidate and the current prompt
    /// body before anything installs. The default, and what `add` requires.
    Prove,
    /// Install an update whose claims were already proven, referentially and in
    /// full, against the exact bytes they name. This is the capture verbs' mode:
    /// a reference-bearing edit proves its ranges against the post-edit working
    /// tree, which is the content the reference is about, and the candidate it
    /// re-commits is the module's unchanged committed output. Re-proving the
    /// reference against those older bytes would judge a claim nobody made. The
    /// guard is untouched: the whole transaction, decision table, journal, and
    /// recovery run exactly as they do for `commit`.
    PreProven,
    /// The explicit escape hatch: install unproven and record the module's
    /// attribution as stale.
    Escape,
}

/// Run a commit. It never panics and never returns an error: every path
/// produces a canonical payload naming whether blobs or provenance were
/// published, and no path publishes semantic state partially.
pub fn commit(
    workspace: &Path,
    receipt_path: &Path,
    candidate_dir: &Path,
    attribution_path: Option<&Path>,
    no_verify: bool,
) -> CommitReport {
    let mode = if no_verify {
        AttributionMode::Escape
    } else {
        AttributionMode::Prove
    };
    commit_with_mode(workspace, receipt_path, candidate_dir, attribution_path, mode)
}

/// Run a commit under an explicit attribution mode.
pub fn commit_with_mode(
    workspace: &Path,
    receipt_path: &Path,
    candidate_dir: &Path,
    attribution_path: Option<&Path>,
    mode: AttributionMode,
) -> CommitReport {
    let mut published = Published::default();
    match run(
        workspace,
        receipt_path,
        candidate_dir,
        attribution_path,
        mode,
        &mut published,
    ) {
        Ok(payload) => CommitReport {
            outcome: OutcomeCode::Success,
            payload,
        },
        Err(err) => CommitReport {
            outcome: err.code,
            payload: error_payload(&err, published.blobs, published.provenance),
        },
    }
}

fn run(
    workspace: &Path,
    receipt_path: &Path,
    candidate_dir: &Path,
    attribution_path: Option<&Path>,
    mode: AttributionMode,
    published: &mut Published,
) -> Result<Value> {
    let store = disk::init(workspace)?;
    // A crashed predecessor's marker is rolled forward before this commit reads
    // anything, so it never observes a half-applied head.
    recover(&store)?;

    let receipt_bytes =
        std::fs::read(receipt_path).map_err(|e| disk::io(receipt_path, &e))?;
    let receipt = parse_receipt(&receipt_bytes)?;
    let target = builtin_target(&receipt.target)?;
    let sources = discover_sources(workspace)?;

    // 1. Ingest. Every later step reads these bytes, never the candidate
    //    directory, so tampering with the directory afterwards changes nothing.
    let candidate = ingest(&scan_candidate(candidate_dir)?, default_limits())?;
    let root = placement_of(&sources, &receipt.module)?;
    check_candidate_shape(&target, &root, &candidate)?;

    // 2. Verify against independently recomputed identities, before publishing.
    crate::transaction::verify_receipt(&store, &sources, &receipt, &candidate)?;

    // 2b. Prove the attribution update the candidate carries, or refuse to
    //     install without one. The escape hatch installs it unproven and stale.
    let built = build_attribution(
        &sources,
        &receipt,
        &target,
        &root,
        &candidate,
        attribution_path,
        mode,
    )?;

    // 3. Extract the surface and derive the whole transition.
    let derived = derive_commit(&target, &root, &receipt, &candidate, built.as_ref())?;

    // 4. Publish blobs and provenance outside any lock.
    publish_all(&store, &derived.objects, &derived.transition_id)?;
    // The module's committed prompt bytes ride along as a content-addressed
    // blob named by the prompt hash the attribution already records, so
    // `napl prompt` materializes spec prose from the snapshot, never the tree.
    if let Some(src) = sources.iter().find(|s| s.module == receipt.module) {
        disk::publish(
            &store,
            napl_store::store_hash::ObjectKind::Blob,
            src.normalized_body.as_bytes(),
            &derived.transition_id,
        )?;
    }
    published.blobs = true;
    published.provenance = true;

    // 5. The bounded critical section.
    let mut payload =
        install(&store, workspace, &target, &root, &receipt, &sources, &candidate, &derived)?;

    // 6. The automatic repack, after the critical section and outside every
    //    lock. Nobody is required to type `gc`: a store whose loose-object count
    //    crossed the compiled-in bound packs itself here and says what it packed.
    if let Some(repack) = crate::porcelain::repack_if_loose(&store)? {
        payload["repack"] = repack;
    }
    Ok(payload)
}

#[allow(clippy::too_many_arguments)]
fn install(
    store: &Store,
    workspace: &Path,
    target: &TargetDef,
    root: &str,
    receipt: &Receipt,
    sources: &[SourceModule],
    candidate: &Candidate,
    derived: &DerivedCommit,
) -> Result<Value> {
    let module_lock = disk::take_lock(store, &lock_key(&target.name, &receipt.module))?;
    let pointer_lock = match disk::take_lock(store, POINTER_LOCK) {
        Ok(guard) => guard,
        Err(err) => {
            disk::release_lock(module_lock)?;
            return Err(err);
        }
    };
    let outcome =
        locked_install(store, workspace, target, root, receipt, sources, candidate, derived);
    disk::release_lock(pointer_lock)?;
    disk::release_lock(module_lock)?;
    outcome
}

#[allow(clippy::too_many_arguments)]
fn locked_install(
    store: &Store,
    workspace: &Path,
    target: &TargetDef,
    root: &str,
    receipt: &Receipt,
    sources: &[SourceModule],
    candidate: &Candidate,
    derived: &DerivedCommit,
) -> Result<Value> {
    let head = store.head()?;

    // The footprint recheck: identities recomputed at the head that actually
    // won, never at the head the receipt assumed.
    let head_slice = slice_at(
        store,
        sources,
        &target.name,
        &receipt.module,
        head.as_deref(),
    )?;
    let states = head_states(store, head.as_deref())?;
    let head_state_key = state_of(store, &states, target, &receipt.module)?.1;
    let arriving = Arriving {
        input_key: receipt.input_key.clone(),
        base_state_key: receipt.base_state_key.clone(),
        base_snapshot: receipt.base_store_snapshot.clone(),
        write_set: derived.transition.footprint.write_set.iter().cloned().collect(),
    };
    let head_facts = Head {
        snapshot: head.clone(),
        input_key: head_slice.input_key,
        base_state_key: head_state_key,
        intervening_write_set: intervening_write_set(
            store,
            head.as_deref(),
            receipt.base_store_snapshot.as_deref(),
        )?,
    };
    if let Some(rejected) = rejection(&decide(&arriving, &head_facts)) {
        return Err(rejected);
    }

    let accepted = accept(
        store,
        target,
        root,
        candidate,
        derived,
        head.as_deref(),
        receipt.base_store_snapshot.as_deref(),
    )?;
    publish_all(store, &accepted.objects, &derived.transition_id)?;

    // The marker is durable before the pointer moves, so a crash anywhere after
    // this point leaves a plan recovery derives from content alone.
    let marker = CommitMarker {
        domain: receipt.module.clone(),
        owner: derived.transition_id.clone(),
        snapshot: accepted.snapshot.clone(),
        steps: accepted.steps.clone(),
    };
    disk::write_marker(store, &marker)?;
    disk::compare_and_set_head(store, head.as_deref(), &accepted.snapshot)?;
    apply_steps(store, workspace, &marker)?;
    disk::delete_marker(store, &accepted.snapshot)?;

    Ok(success_payload(derived, &accepted))
}

/// Roll every recoverable commit marker forward, then drop it.
///
/// The disposition is `napl-store`'s: a marker whose snapshot is HEAD or an
/// ancestor of HEAD rolls forward; a marker ahead of HEAD is a commit that never
/// landed and is collected. Neither branch consults liveness or wall time.
pub fn recover(store: &Store) -> Result<Vec<String>> {
    let head = store.head()?;
    let mut applied: Vec<String> = Vec::new();
    for snapshot in disk::marker_snapshots(store)? {
        let Some(marker) = disk::read_marker(store, &snapshot)? else {
            continue;
        };
        if head.as_deref() == Some(snapshot.as_str()) {
            apply_steps(store, &store.workspace, &marker)?;
            applied.push(snapshot.clone());
        }
        disk::delete_marker(store, &snapshot)?;
    }
    Ok(applied)
}

fn apply_steps(store: &Store, workspace: &Path, marker: &CommitMarker) -> Result<()> {
    let payload = |hash: &str| get_blob(store, hash);
    for step in &marker.steps {
        apply_step(workspace, step, &payload)?;
    }
    Ok(())
}

fn publish_all(store: &Store, objects: &[PendingObject], owner: &str) -> Result<()> {
    let mut seen: BTreeMap<&str, ()> = BTreeMap::new();
    for object in objects {
        if seen.insert(object.name.as_str(), ()).is_some() {
            continue;
        }
        disk::publish(store, object.kind, &object.payload, owner)?;
    }
    Ok(())
}

/// Prove the attribution update a commit carries, or refuse the commit.
///
/// A commit without an attribution update fails loudly, naming what is missing,
/// unless the escape hatch is set. With the escape hatch, an update installs
/// unproven and is recorded stale, and a commit with no update at all leaves the
/// module's attribution absent. A proven update is validated against the ingested
/// candidate and the current normalized prompt body before anything installs. A
/// pre-proven update installs fresh without a second validation, because its
/// claims were already proven against the exact bytes they name.
#[allow(clippy::too_many_arguments)]
fn build_attribution(
    sources: &[SourceModule],
    receipt: &Receipt,
    target: &TargetDef,
    root: &str,
    candidate: &Candidate,
    attribution_path: Option<&Path>,
    mode: AttributionMode,
) -> Result<Option<BuiltAttribution>> {
    let no_verify = mode == AttributionMode::Escape;
    let bytes = match attribution_path {
        Some(path) => std::fs::read(path).map_err(|e| disk::io(path, &e))?,
        None => {
            if no_verify {
                return Ok(None);
            }
            return Err(error(
                OutcomeCode::InvalidCandidate,
                format!(
                    "commit of module {:?} for target {:?} carries no attribution update; supply --attribution <file> or --no-verify",
                    receipt.module, target.name
                ),
            ));
        }
    };
    let text = String::from_utf8(bytes).map_err(|_| {
        error(
            OutcomeCode::InvalidCandidate,
            "attribution update is not valid UTF-8",
        )
    })?;
    let mut map = attribution::parse(&text).ok_or_else(|| {
        error(
            OutcomeCode::InvalidCandidate,
            "attribution update is not a parseable record",
        )
    })?;
    map.stale = no_verify;

    let source = sources
        .iter()
        .find(|source| source.module == receipt.module)
        .ok_or_else(|| {
            error(
                OutcomeCode::MappingIntegrity,
                format!("module {:?} has no prompt file in the workspace", receipt.module),
            )
        })?;
    if mode == AttributionMode::Prove {
        let body_lines = source.normalized_body.lines().count() as u32;
        attribution::validate(
            target,
            root,
            &receipt.module,
            &candidate.files,
            body_lines,
            &map,
        )?;
    }

    let yaml = attribution::to_yaml(&map);
    let state = AttributionState {
        record: attribution::record_hash(&map),
        prompt_hash: source.normalized_source_hash.clone(),
        stale: no_verify,
    };
    Ok(Some(BuiltAttribution {
        state,
        yaml,
        view_path: attribution::view_path(&receipt.module),
    }))
}

/// The lock name a module's domain is keyed by. There is no global write lock:
/// two modules commit concurrently without ever contending.
pub fn lock_key(target: &str, module: &str) -> String {
    format!("module-{target}-{}", crate::paths::encode_name(module))
}

/// The crate directory a module's prompt sits in, read off the discovered
/// sources so the placement follows the prompt's location and nothing else.
fn placement_of(sources: &[SourceModule], module: &str) -> Result<String> {
    sources
        .iter()
        .find(|source| source.module == module)
        .map(placement_root)
        .ok_or_else(|| {
            error(
                OutcomeCode::MappingIntegrity,
                format!("module {module:?} has no prompt file in the workspace"),
            )
        })
}
