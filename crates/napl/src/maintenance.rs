//! `gc`, `fsck`, and `restore`: the three maintenance derivations.
//!
//! All three are decisions over content. None of them consults a clock, a
//! process table, or a wall-time budget: a sweep keeps what a named head
//! reaches, an integrity pass reports what fails to verify, and a repair plan
//! either names an unambiguous move or blocks.

use std::collections::{BTreeMap, BTreeSet};

use napl_store::store_hash::{verify_object, ObjectKind};
use serde_json::{json, Value};

use crate::error::Result;
use crate::objects::{event_transition, snapshot_event, snapshot_states, walk_events};
use crate::store_view::{get_json, load_tree_objects, ObjectSource};

// ------------------------------------------------------------------- gc

/// Every object reachable from a named head.
///
/// Reachability is the whole safety argument for `gc`: the sweep is the
/// complement of this set, so an object this walk reaches is never a candidate
/// for collection, whatever else is happening concurrently.
pub fn reachable_from_head(source: &dyn ObjectSource, head: &str) -> Result<BTreeSet<String>> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    out.insert(head.to_string());

    let head_event = snapshot_event(source, head)?;
    for event in walk_events(source, &head_event, None)? {
        out.insert(event.clone());
        let transition = event_transition(source, &event)?;
        out.insert(transition.clone());
        let body = get_json(source, &transition, ObjectKind::Transition)?;
        for key in ["newState", "receipt", "surface"] {
            if let Some(name) = body[key].as_str() {
                out.insert(name.to_string());
            }
        }
    }

    for state_hash in snapshot_states(source, head)?.values() {
        out.insert(state_hash.clone());
        let state = get_json(source, state_hash, ObjectKind::ModuleState)?;
        if let Some(surface) = state["surfaceHash"].as_str() {
            out.insert(surface.to_string());
        }
        // The attribution record blob and the committed prompt blob it names by
        // hash both survive gc: the language server reads the record, and
        // `napl prompt` reads the prompt bytes at their snapshot.
        if let Some(record) = state["attribution"]["record"].as_str() {
            out.insert(record.to_string());
        }
        if let Some(prompt) = state["attribution"]["promptHash"].as_str() {
            out.insert(prompt.to_string());
        }
        let Some(tree) = state["outputTree"].as_str() else {
            continue;
        };
        let mut trees = BTreeMap::new();
        load_tree_objects(source, tree, &mut trees)?;
        for (name, node) in &trees {
            out.insert(name.clone());
            for entry in &node.entries {
                out.insert(entry.hash.clone());
            }
        }
    }
    Ok(out)
}

/// The sweep: every object no named head reaches, in canonical order.
pub fn plan_sweep(all: &BTreeSet<String>, reachable: &BTreeSet<String>) -> Vec<String> {
    all.difference(reachable).cloned().collect()
}

/// The canonical JSON body of a gc report.
pub fn gc_json(swept: &[String], kept: usize) -> Value {
    json!({
        "contractVersion": crate::version::CONTRACT_VERSION,
        "kept": kept as u64,
        "swept": swept,
    })
}

// ----------------------------------------------------------------- fsck

/// One integrity failure.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum FsckFinding {
    /// The object's bytes do not hash to its name, or its envelope is malformed.
    HashMismatch { object: String, detail: String },
    /// An event names a parent the store does not hold.
    MissingParent { event: String, parent: String },
    /// A recorded object names an object the store does not hold.
    MissingObject { from: String, missing: String },
}

/// Verify every object's envelope and every causal parent link.
pub fn fsck(source: &dyn ObjectSource) -> Result<Vec<FsckFinding>> {
    let mut findings: Vec<FsckFinding> = Vec::new();
    let names = source.names()?;
    let present: BTreeSet<&String> = names.iter().collect();

    for name in &names {
        let Some(bytes) = source.envelope(name)? else {
            continue;
        };
        let verified = match verify_object(name, &bytes) {
            Ok(verified) => verified,
            Err(e) => {
                findings.push(FsckFinding::HashMismatch {
                    object: name.clone(),
                    detail: e.to_string(),
                });
                continue;
            }
        };
        if verified.kind == ObjectKind::Blob {
            continue;
        }
        let Ok(value) = serde_json::from_slice::<Value>(&verified.payload) else {
            continue;
        };
        if verified.kind == ObjectKind::Event {
            for parent in value["parents"].as_array().cloned().unwrap_or_default() {
                if let Some(parent) = parent.as_str() {
                    if !present.contains(&parent.to_string()) {
                        findings.push(FsckFinding::MissingParent {
                            event: name.clone(),
                            parent: parent.to_string(),
                        });
                    }
                }
            }
        }
        for referenced in structural_refs(verified.kind, &value) {
            if !present.contains(&referenced) {
                findings.push(FsckFinding::MissingObject {
                    from: name.clone(),
                    missing: referenced,
                });
            }
        }
    }
    findings.sort();
    findings.dedup();
    Ok(findings)
}

/// The objects a record structurally points at.
///
/// Only structural links count. A record also carries *keys* — a `baseStateKey`,
/// a `baseWorkspaceHash`, an `inputKey` — which are identities of states and
/// derivations rather than names of stored objects, and demanding that those
/// resolve would report a healthy store as broken.
fn structural_refs(kind: ObjectKind, value: &Value) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    let mut take = |name: Option<&str>| {
        if let Some(name) = name.filter(|n| crate::canon::is_object_name(n)) {
            out.insert(name.to_string());
        }
    };
    match kind {
        ObjectKind::Tree => {
            for entry in value["entries"].as_array().cloned().unwrap_or_default() {
                take(entry["hash"].as_str());
            }
        }
        ObjectKind::Snapshot => {
            for entry in value["states"].as_array().cloned().unwrap_or_default() {
                take(entry["state"].as_str());
            }
        }
        ObjectKind::ModuleState => {
            take(value["outputTree"].as_str());
            take(value["surfaceHash"].as_str());
        }
        ObjectKind::Transition => {
            for key in ["newState", "receipt", "surface"] {
                take(value[key].as_str());
            }
        }
        ObjectKind::Event => take(value["content"].as_str()),
        _ => {}
    }
    out
}

/// The canonical JSON body of an fsck report.
pub fn fsck_json(findings: &[FsckFinding]) -> Value {
    let entries: Vec<Value> = findings
        .iter()
        .map(|finding| match finding {
            FsckFinding::HashMismatch { object, detail } => json!({
                "detail": detail,
                "kind": "hash-mismatch",
                "object": object,
            }),
            FsckFinding::MissingParent { event, parent } => json!({
                "event": event,
                "kind": "missing-parent",
                "parent": parent,
            }),
            FsckFinding::MissingObject { from, missing } => json!({
                "from": from,
                "kind": "missing-object",
                "missing": missing,
            }),
        })
        .collect();
    json!({
        "contractVersion": crate::version::CONTRACT_VERSION,
        "findings": entries,
        "healthy": findings.is_empty(),
    })
}

// -------------------------------------------------------------- restore

/// One `path -> blob` fact, from the committed state or from the working tree.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileFact {
    pub path: String,
    pub hash: String,
}

/// One step of a repair plan.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum RestoreStep {
    /// The content is present at the wrong path and exactly one candidate
    /// explains it.
    Move { from: String, to: String },
    /// The content is not in the working tree; reinstall it from the store.
    Write { path: String, hash: String },
    /// The working tree holds a file the committed state does not own.
    Remove { path: String },
}

/// A repair plan, or the reason there is no unambiguous one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestorePlan {
    Apply(Vec<RestoreStep>),
    Blocked {
        path: String,
        candidates: Vec<String>,
    },
}

/// Derive a repair plan from persisted evidence alone.
///
/// A missing file whose exact content sits at exactly one unexpected path is an
/// unambiguous move and installs. Two candidates is an ambiguity, and ambiguity
/// blocks: liveness and wall time never get a vote.
pub fn plan_restore(expected: &[FileFact], observed: &[FileFact]) -> RestorePlan {
    let expected_paths: BTreeSet<&String> = expected.iter().map(|f| &f.path).collect();
    let observed_by_path: BTreeMap<&String, &String> =
        observed.iter().map(|f| (&f.path, &f.hash)).collect();

    let mut steps: Vec<RestoreStep> = Vec::new();
    for want in expected {
        if observed_by_path.get(&want.path) == Some(&&want.hash) {
            continue;
        }
        if observed_by_path.contains_key(&want.path) {
            steps.push(RestoreStep::Write {
                path: want.path.clone(),
                hash: want.hash.clone(),
            });
            continue;
        }
        let mut candidates: Vec<String> = observed
            .iter()
            .filter(|found| found.hash == want.hash && !expected_paths.contains(&found.path))
            .map(|found| found.path.clone())
            .collect();
        candidates.sort();
        candidates.dedup();
        match candidates.len() {
            0 => steps.push(RestoreStep::Write {
                path: want.path.clone(),
                hash: want.hash.clone(),
            }),
            1 => steps.push(RestoreStep::Move {
                from: candidates[0].clone(),
                to: want.path.clone(),
            }),
            _ => {
                return RestorePlan::Blocked {
                    path: want.path.clone(),
                    candidates,
                }
            }
        }
    }

    let moved: BTreeSet<String> = steps
        .iter()
        .filter_map(|step| match step {
            RestoreStep::Move { from, .. } => Some(from.clone()),
            _ => None,
        })
        .collect();
    for found in observed {
        if !expected_paths.contains(&found.path) && !moved.contains(&found.path) {
            steps.push(RestoreStep::Remove {
                path: found.path.clone(),
            });
        }
    }

    steps.sort();
    RestorePlan::Apply(steps)
}

/// The canonical JSON body of a restore plan.
pub fn restore_json(plan: &RestorePlan) -> Value {
    match plan {
        RestorePlan::Blocked { path, candidates } => json!({
            "candidates": candidates,
            "contractVersion": crate::version::CONTRACT_VERSION,
            "outcome": "blocked",
            "path": path,
        }),
        RestorePlan::Apply(steps) => {
            let entries: Vec<Value> = steps
                .iter()
                .map(|step| match step {
                    RestoreStep::Move { from, to } => {
                        json!({ "from": from, "op": "move", "to": to })
                    }
                    RestoreStep::Write { path, hash } => {
                        json!({ "hash": hash, "op": "write", "path": path })
                    }
                    RestoreStep::Remove { path } => json!({ "op": "remove", "path": path }),
                })
                .collect();
            json!({
                "contractVersion": crate::version::CONTRACT_VERSION,
                "outcome": "plan",
                "steps": entries,
            })
        }
    }
}
