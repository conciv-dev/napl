//! `napl remove`: the end of a module's tenancy, through the guarded door.
//!
//! Removal is the mirror of a commit and takes the same path: it derives
//! everything before any lock, then holds the module lock and the pointer lock
//! for one bounded critical section that publishes a snapshot without the
//! module's state and applies a fixed list of install steps. What it publishes
//! is an absence, so there is no candidate to ingest, no surface to extract, and
//! no receipt to reproduce; everything else is the commit path unchanged.
//!
//! It removes tenancy and never history. The store is append-only: every prior
//! snapshot still names the module's states, and every read verb answers about
//! them exactly as it did before.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use napl_store::store_hash::ObjectKind;
use napl_store::store_tree::{TreeChange, FILE_MODE};
use napl_store::store_txn_core::{plan_install_steps, CommitMarker};
use serde_json::{json, Value};

use crate::commit::{lock_key, recover, CommitReport};
use crate::compile::{base_output_files, head_states};
use crate::disk::{self, Store, POINTER_LOCK};
use crate::error::{error, error_payload, OutcomeCode, Result};
use crate::objects::{
    event_hash, event_json, ownership_write_key, read_module_state, snapshot_hash, snapshot_json,
    state_write_key, transition_hash, transition_json, Footprint, Transition,
};
use crate::store_view::{get_blob, ObjectSource};
use crate::target::{builtin_target, is_manifest_path, projection_owned_paths, TargetDef};
use crate::transaction::PendingObject;
use crate::workspace::{apply_step, discover_sources};

/// The transition kind a removal records, so history never confuses the end of a
/// tenancy with a commit that installed something.
pub const MODULE_REMOVED: &str = "module-removed";

/// End a module's tenancy: publish a snapshot without its state, delete the
/// files it owned, re-derive every projection that named it, and close its
/// attribution record.
pub fn remove_module(workspace: &Path, target_name: &str, module: &str) -> CommitReport {
    match run(workspace, target_name, module) {
        Ok(payload) => CommitReport {
            outcome: OutcomeCode::Success,
            payload,
        },
        Err(err) => CommitReport {
            outcome: err.code,
            payload: error_payload(&err, false, false),
        },
    }
}

fn run(workspace: &Path, target_name: &str, module: &str) -> Result<Value> {
    let target = builtin_target(target_name)?;
    let store = disk::init(workspace)?;
    recover(&store)?;

    let head = store.head()?;
    let states = head_states(&store, head.as_deref())?;
    let key = (target.name.clone(), module.to_string());
    let Some(state_key) = states.get(&key).cloned() else {
        return Err(error(
            OutcomeCode::MappingIntegrity,
            format!(
                "module {module:?} has no committed state for target {:?}, so there is no tenancy to end",
                target.name
            ),
        ));
    };

    let sources = discover_sources(workspace)?;
    let dependents = dependents_of(&sources, &states, &target, module);
    if !dependents.is_empty() {
        return Err(error(
            OutcomeCode::InvalidCandidate,
            format!(
                "module {module:?} is depended on by {}, and a removal never leaves a committed module pointing at an absence; remove the dependents first",
                dependents.join(", ")
            ),
        ));
    }

    let state = read_module_state(&store, &state_key)?;
    let owned: BTreeMap<String, String> = base_output_files(&store, &state)?
        .into_iter()
        .collect();
    let drifted = drifted_paths(workspace, &owned)?;
    if !drifted.is_empty() {
        return Err(error(
            OutcomeCode::BaseOutputChanged,
            format!(
                "module {module:?} has drifted from its committed state at {}, and what a removal removes is the committed module and never unseen edits",
                drifted.join(", ")
            ),
        ));
    }

    let transition = Transition {
        module: module.to_string(),
        target: target.name.clone(),
        input_key: state.input_key.clone().unwrap_or_default(),
        base_state_key: state_key.clone(),
        new_state: String::new(),
        receipt: String::new(),
        surface: String::new(),
        footprint: Footprint {
            read_set: vec![format!("base-state:{state_key}")],
            write_set: vec![
                ownership_write_key(&placement_of(&owned)),
                state_write_key(&target.name, module),
            ],
            derived_projections: Vec::new(),
            install_paths: Vec::new(),
        },
        kind: Some(MODULE_REMOVED.to_string()),
        prompt: None,
    };
    let transition_id = transition_hash(&transition);
    publish_all(
        &store,
        &[json_pending(
            ObjectKind::Transition,
            &transition_json(&transition),
        )],
        &transition_id,
    )?;

    install(
        &store,
        workspace,
        &target,
        module,
        &state_key,
        &transition_id,
        &owned,
        &sources,
    )
}

/// Every committed module that declares a dependency on the one leaving.
///
/// Declared dependencies are the prompt's, and tenancy is the store's, so a
/// dependent counts only when it is both: a prompt naming the module and a
/// committed state for the same target. A prompt that names it but has never
/// committed is not yet a tenant and blocks nothing.
fn dependents_of(
    sources: &[crate::source::SourceModule],
    states: &BTreeMap<(String, String), String>,
    target: &TargetDef,
    module: &str,
) -> Vec<String> {
    let mut out: Vec<String> = sources
        .iter()
        .filter(|source| source.module != module)
        .filter(|source| source.deps.iter().any(|dep| dep == module))
        .filter(|source| states.contains_key(&(target.name.clone(), source.module.clone())))
        .map(|source| source.module.clone())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The owned paths whose working-tree bytes no longer match what was committed.
fn drifted_paths(workspace: &Path, owned: &BTreeMap<String, String>) -> Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for (path, blob) in owned {
        let bytes = std::fs::read(workspace.join(path)).ok();
        if crate::attribution::code_drifted(Some(blob.as_str()), bytes.as_deref()) {
            out.push(path.clone());
        }
    }
    Ok(out)
}

/// The placement root the module's committed files occupy, read off the bytes
/// themselves so the ownership write key names the crate the removal touches.
fn placement_of(owned: &BTreeMap<String, String>) -> String {
    let mut roots: BTreeSet<String> = BTreeSet::new();
    for path in owned.keys() {
        if let Some((root, _)) = path.split_once("/src/") {
            roots.insert(root.to_string());
        }
    }
    roots.into_iter().next().unwrap_or_default()
}

#[allow(clippy::too_many_arguments)]
fn install(
    store: &Store,
    workspace: &Path,
    target: &TargetDef,
    module: &str,
    state_key: &str,
    transition_id: &str,
    owned: &BTreeMap<String, String>,
    sources: &[crate::source::SourceModule],
) -> Result<Value> {
    let module_lock = disk::take_lock(store, &lock_key(&target.name, module))?;
    let pointer_lock = match disk::take_lock(store, POINTER_LOCK) {
        Ok(guard) => guard,
        Err(err) => {
            disk::release_lock(module_lock)?;
            return Err(err);
        }
    };
    let outcome = locked_remove(
        store,
        workspace,
        target,
        module,
        state_key,
        transition_id,
        owned,
        sources,
    );
    disk::release_lock(pointer_lock)?;
    disk::release_lock(module_lock)?;
    outcome
}

#[allow(clippy::too_many_arguments)]
fn locked_remove(
    store: &Store,
    workspace: &Path,
    target: &TargetDef,
    module: &str,
    state_key: &str,
    transition_id: &str,
    owned: &BTreeMap<String, String>,
    sources: &[crate::source::SourceModule],
) -> Result<Value> {
    let head = store.head()?;
    let mut states = head_states(store, head.as_deref())?;
    let key = (target.name.clone(), module.to_string());
    if states.get(&key).map(String::as_str) != Some(state_key) {
        return Err(error(
            OutcomeCode::WriteConflict,
            format!("module {module:?} moved under this removal; re-run `napl remove {module}`"),
        ));
    }
    states.remove(&key);

    let parents: Vec<String> = match head.as_deref() {
        Some(snapshot) => vec![crate::objects::snapshot_event(store, snapshot)?],
        None => Vec::new(),
    };
    let event = event_hash(transition_id, &parents);
    let snapshot = snapshot_hash(&event, &states);

    let mut objects = vec![
        json_pending(ObjectKind::Event, &event_json(transition_id, &parents)),
        json_pending(ObjectKind::Snapshot, &snapshot_json(&event, &states)),
    ];

    let leaving = crate_root(owned, target);
    let projections = projection_owned_paths(target, &leaving);
    let mut changes: Vec<TreeChange> = Vec::new();
    for (path, hash) in owned {
        if projections.iter().any(|p| p == path) || is_manifest_path(target, path) {
            continue;
        }
        changes.push(TreeChange::Removed {
            path: path.clone(),
            hash: hash.clone(),
            mode: FILE_MODE,
        });
    }

    let mut projected: Vec<String> = Vec::new();
    let mut roots = crate_roots(store, target, &states)?;
    roots.insert(leaving);
    for root in roots {
        let (path, bytes) = re_derive(store, target, &root, &states)?;
        objects.push(blob_pending(&bytes));
        changes.push(TreeChange::Added {
            path: path.clone(),
            hash: napl_store::store_hash::object_name(ObjectKind::Blob, &bytes),
            mode: FILE_MODE,
        });
        projected.push(path);
    }

    let view = crate::attribution::view_path(module);
    changes.push(TreeChange::Removed {
        path: view.clone(),
        hash: String::new(),
        mode: FILE_MODE,
    });

    let deleted: Vec<String> = changes
        .iter()
        .filter_map(|change| match change {
            TreeChange::Removed { path, .. } => Some(path.clone()),
            _ => None,
        })
        .collect();
    let steps = plan_install_steps(&changes);
    publish_all(store, &objects, transition_id)?;

    let marker = CommitMarker {
        domain: module.to_string(),
        owner: transition_id.to_string(),
        snapshot: snapshot.clone(),
        steps: steps.clone(),
    };
    disk::write_marker(store, &marker)?;
    disk::compare_and_set_head(store, head.as_deref(), &snapshot)?;
    for step in &steps {
        apply_step(workspace, step, &|hash| get_blob(store, hash))?;
    }
    disk::delete_marker(store, &snapshot)?;

    let prompt = sources
        .iter()
        .find(|source| source.module == module)
        .map(|source| source.path.clone());

    Ok(json!({
        "blobsPublished": true,
        "contractVersion": crate::version::CONTRACT_VERSION,
        "deleted": deleted,
        "derivedProjections": projected,
        "head": snapshot,
        "historyRetained": {
            "detail": "removal ends a tenancy and never history: every prior snapshot still names this module's states, and every read verb answers about them unchanged",
            "lastState": state_key,
        },
        "kind": MODULE_REMOVED,
        "module": module,
        "outcome": "success",
        "provenancePublished": true,
        "readyToDelete": ready_to_delete(prompt.as_deref()),
        "semanticStatePublished": true,
        "target": target.name,
        "transition": transition_id,
    }))
}

/// What the user still owns after a removal, reported and never touched: the
/// module's prompt file, and the manifest that may now carry a dependency
/// nothing needs.
fn ready_to_delete(prompt: Option<&str>) -> Value {
    json!({
        "detail": "these are yours, like every manifest: removal reports them and touches neither",
        "manifest": "review the crate manifest for a dependency only the removed module needed",
        "prompt": prompt,
    })
}

/// The crate root the removed module's files sat under.
fn crate_root(owned: &BTreeMap<String, String>, target: &TargetDef) -> String {
    let marker = format!("/{}/", target.source_dir);
    owned
        .keys()
        .filter_map(|path| path.split_once(&marker).map(|(root, _)| root.to_string()))
        .next()
        .unwrap_or_default()
}

/// Every crate root the remaining states still occupy. The caller adds the one
/// the removed module has just left, because that crate's entry file is exactly
/// the projection a removal must re-derive, and no surviving state names it.
fn crate_roots(
    store: &Store,
    target: &TargetDef,
    states: &BTreeMap<(String, String), String>,
) -> Result<BTreeSet<String>> {
    let marker = format!("/{}/", target.source_dir);
    let mut roots: BTreeSet<String> = BTreeSet::new();
    for ((state_target, _module), state_key) in states {
        if state_target != &target.name {
            continue;
        }
        let state = read_module_state(store, state_key)?;
        for (path, _hash) in base_output_files(store, &state)? {
            if let Some((root, _)) = path.split_once(&marker) {
                roots.insert(root.to_string());
            }
        }
    }
    Ok(roots)
}

/// Re-derive one crate's entry file from the states that survive the removal.
///
/// This is the whole of the projection law at work: the entry file is a function
/// of the committed states, so the module stops being named the moment no state
/// owns its files, and nothing here has to know which line to strike.
fn re_derive(
    store: &Store,
    target: &TargetDef,
    root: &str,
    states: &BTreeMap<(String, String), String>,
) -> Result<(String, Vec<u8>)> {
    let src_root = crate::paths::join_root(root, &target.source_dir);
    let mut files: Vec<String> = Vec::new();
    let mut providers: Vec<String> = Vec::new();
    for ((state_target, _module), state_key) in states {
        if state_target != &target.name {
            continue;
        }
        let state = read_module_state(store, state_key)?;
        let owned = base_output_files(store, &state)?;
        if !owned
            .iter()
            .any(|(path, _)| crate::paths::is_under(path, &src_root))
        {
            continue;
        }
        for (path, _hash) in &owned {
            files.push(path.clone());
        }
        for item in crate::compile::read_surface_items(store, &state.surface_hash)? {
            if item.kind != "fn" {
                continue;
            }
            let Some(prefix) = item.path.strip_suffix("::commands") else {
                continue;
            };
            if !prefix.is_empty() && !prefix.contains(' ') {
                providers.push(prefix.to_string());
            }
        }
    }
    Ok(crate::target::derive_lib_projection(
        target, root, &files, &providers,
    ))
}

fn publish_all(store: &Store, objects: &[PendingObject], owner: &str) -> Result<()> {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for object in objects {
        if !seen.insert(object.name.as_str()) {
            continue;
        }
        disk::publish(store, object.kind, &object.payload, owner)?;
    }
    Ok(())
}

fn json_pending(kind: ObjectKind, value: &Value) -> PendingObject {
    let (name, payload) = crate::canon::hash_json(kind, value);
    PendingObject {
        name,
        kind,
        payload,
    }
}

fn blob_pending(bytes: &[u8]) -> PendingObject {
    PendingObject {
        name: napl_store::store_hash::object_name(ObjectKind::Blob, bytes),
        kind: ObjectKind::Blob,
        payload: bytes.to_vec(),
    }
}
