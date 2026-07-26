//! Store reduce: the typed query layer over the content-addressed store.
//!
//! The derived-view reducer of the NAPL content-addressed store: a rebuildable
//! cache keyed by the current HEAD, never authority and never a full scan. It
//! follows spines only, and reads every object through one trusted gate that
//! verifies the object against its name before any field is believed.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use store_hash::ObjectKind;

#[cfg(test)]
mod tests;

const GENESIS_SENTINEL: &str =
    "0000000000000000000000000000000000000000000000000000000000000000";

fn is_genesis_sentinel(name: &str) -> bool {
    name == GENESIS_SENTINEL
}

/// The store's read surface: the reducer's entire dependency on storage.
pub trait ObjectProvider {
    /// The full envelope bytes of the object named `hash`, or `None` when the
    /// provider does not hold it. The bytes are unverified.
    fn object_bytes(&self, hash: &str) -> Option<Vec<u8>>;

    /// The current HEAD snapshot's object name, or `None` when the store has
    /// no HEAD yet.
    fn head_snapshot_hash(&self) -> Option<String>;
}

/// Why a reducer query failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReduceError {
    /// An object whose bytes fail verification, whose kind is not the kind the
    /// reference demanded, or whose payload fails its upstream validator.
    CorruptObject(String),
    /// An object a query must resolve that the provider does not hold.
    MissingObject(String),
    /// A query that cannot answer across the `unknown` state sentinel.
    UnsupportedForLegacy,
}

impl std::fmt::Display for ReduceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReduceError::CorruptObject(name) => write!(f, "corrupt store object {name}"),
            ReduceError::MissingObject(name) => write!(f, "missing store object {name}"),
            ReduceError::UnsupportedForLegacy => {
                write!(f, "query unsupported across a legacy state boundary")
            }
        }
    }
}

/// A module's status and language-server classification at HEAD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Classification {
    /// The working state matches an attributed HEAD.
    #[serde(rename = "clean")]
    Clean,
    /// No generated artifacts exist for this target.
    #[serde(rename = "never-generated")]
    NeverGenerated,
    /// The observed prompt differs from the HEAD prompt.
    #[serde(rename = "prompt-stale")]
    PromptStale,
    /// The observed generated tree differs from the HEAD tree.
    #[serde(rename = "drifted")]
    Drifted,
    /// The generated files match but were never attributed.
    #[serde(rename = "unattributed")]
    Unattributed,
    /// The HEAD event is a reword.
    #[serde(rename = "reworded")]
    Reworded,
    /// The HEAD event is an interrupted gen or derivation.
    #[serde(rename = "interrupted")]
    Interrupted,
    /// The HEAD event is a move.
    #[serde(rename = "moved")]
    Moved,
    /// The module has current state at HEAD but no recorded generating event:
    /// its root entry's `event_head` is the genesis sentinel.
    #[serde(rename = "current-state-only")]
    CurrentStateOnly,
}

/// The caller's snapshot of a module's current on-disk hashes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Observed {
    /// The hash of the module's current on-disk prompt bytes, or `None` when
    /// the prompt file is absent.
    #[serde(rename = "promptBlob", skip_serializing_if = "Option::is_none")]
    pub prompt_blob: Option<String>,
    /// The hash of the target's current on-disk generated tree, or `None` when
    /// it is absent.
    #[serde(rename = "generatedTree", skip_serializing_if = "Option::is_none")]
    pub generated_tree: Option<String>,
}

/// Whether a bundle query answered with a full regeneration or a diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BundleMode {
    /// There is no baseline to diff against.
    #[serde(rename = "full")]
    Full,
    /// A bundle was assembled.
    #[serde(rename = "diff")]
    Diff,
}

/// The answer of a bundle-since query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleQuery {
    #[serde(rename = "mode")]
    pub mode: BundleMode,
    /// Present exactly when `mode` is `Diff`, absent exactly when `mode` is
    /// `Full`.
    #[serde(rename = "bundle", skip_serializing_if = "Option::is_none")]
    pub bundle: Option<store_diff::Bundle>,
}

/// One step at which a generated path changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileHistoryEntry {
    /// The sequence number of the snapshot at which the change was committed.
    #[serde(rename = "seq")]
    pub seq: u64,
    #[serde(rename = "change")]
    pub change: store_diff::ChangeKind,
    #[serde(rename = "path")]
    pub path: String,
    /// The path's hash before the change, present for a modified or removed
    /// step.
    #[serde(rename = "oldHash", skip_serializing_if = "Option::is_none")]
    pub old_hash: Option<String>,
    /// The path's hash after the change, present for a modified or added step.
    #[serde(rename = "newHash", skip_serializing_if = "Option::is_none")]
    pub new_hash: Option<String>,
}

/// The prompt-side diff between one event's before and after states.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromptDiff {
    /// `true` when a state side is the `unknown` sentinel, so the diff could
    /// not be materialized and `changes` is empty.
    #[serde(rename = "legacyPartial")]
    pub legacy_partial: bool,
    /// The prompt-side changes in emission order.
    #[serde(rename = "changes")]
    pub changes: Vec<store_diff::ChangedBlock>,
}

/// The exact head-anchored baseline the reconcile consumer diffs against.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DriftBaseline {
    /// The head generated tree root hash for the target.
    #[serde(rename = "generatedTree")]
    pub generated_tree: String,
    /// The head generated tree object itself, resolved and validated.
    #[serde(rename = "tree")]
    pub tree: store_tree::Tree,
}

/// The resolved view of one state for one target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateView {
    /// `true` when the state is the `unknown` sentinel, so the state could not
    /// be materialized and every other field is empty or `None`.
    #[serde(rename = "legacyPartial")]
    pub legacy_partial: bool,
    /// The resolved module-state's prompt blob object name; `None` when the
    /// state is absent or `legacy_partial`.
    #[serde(rename = "promptBlob", skip_serializing_if = "Option::is_none")]
    pub prompt_blob: Option<String>,
    /// The resolved module-state's prompt body; the empty string when the state
    /// is absent or `legacy_partial`.
    #[serde(rename = "prompt")]
    pub prompt: String,
    /// The requested target's generated tree root object name in this state;
    /// `None` when the state is absent, `legacy_partial`, or carries no such
    /// target.
    #[serde(rename = "generatedTree", skip_serializing_if = "Option::is_none")]
    pub generated_tree: Option<String>,
    /// The requested target's generated tree root and every subtree reachable
    /// through its `Dir` entries, each under its own object name.
    #[serde(rename = "treeObjects")]
    pub tree_objects: BTreeMap<String, store_tree::Tree>,
}

/// One node of a module's event graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventNode {
    #[serde(rename = "event")]
    pub event: store_objects::Event,
    /// `false` for a legacy node whose before or after state is the `unknown`
    /// sentinel, `true` otherwise.
    #[serde(rename = "materialized")]
    pub materialized: bool,
    /// The concrete before-state name when known.
    #[serde(rename = "stateBefore", skip_serializing_if = "Option::is_none")]
    pub state_before: Option<String>,
    /// The concrete after-state name when known.
    #[serde(rename = "stateAfter", skip_serializing_if = "Option::is_none")]
    pub state_after: Option<String>,
}

fn read_payload<P: ObjectProvider>(
    provider: &P,
    name: &str,
    kind: ObjectKind,
) -> Result<Vec<u8>, ReduceError> {
    let bytes = provider
        .object_bytes(name)
        .ok_or_else(|| ReduceError::MissingObject(name.to_string()))?;
    let verified = store_hash::verify_object(name, &bytes)
        .map_err(|_| ReduceError::CorruptObject(name.to_string()))?;
    if verified.kind != kind {
        return Err(ReduceError::CorruptObject(name.to_string()));
    }
    Ok(verified.payload)
}

fn read_value<P: ObjectProvider>(
    provider: &P,
    name: &str,
    kind: ObjectKind,
) -> Result<Value, ReduceError> {
    let payload = read_payload(provider, name, kind)?;
    serde_json::from_slice(&payload).map_err(|_| ReduceError::CorruptObject(name.to_string()))
}

fn load_snapshot<P: ObjectProvider>(
    provider: &P,
    name: &str,
) -> Result<store_objects::Snapshot, ReduceError> {
    let value = read_value(provider, name, ObjectKind::Snapshot)?;
    store_objects::validate_snapshot(value)
        .map_err(|_| ReduceError::CorruptObject(name.to_string()))
}

fn load_module_state<P: ObjectProvider>(
    provider: &P,
    name: &str,
) -> Result<store_objects::ModuleState, ReduceError> {
    let value = read_value(provider, name, ObjectKind::ModuleState)?;
    store_objects::validate_module_state(value)
        .map_err(|_| ReduceError::CorruptObject(name.to_string()))
}

fn load_event<P: ObjectProvider>(
    provider: &P,
    name: &str,
) -> Result<store_objects::Event, ReduceError> {
    let value = read_value(provider, name, ObjectKind::Event)?;
    store_objects::validate_event(value).map_err(|_| ReduceError::CorruptObject(name.to_string()))
}

fn load_block_index<P: ObjectProvider>(
    provider: &P,
    name: &str,
) -> Result<store_blocks::BlockIndex, ReduceError> {
    let value = read_value(provider, name, ObjectKind::BlockIndex)?;
    store_blocks::validate_block_index(value)
        .map_err(|_| ReduceError::CorruptObject(name.to_string()))
}

fn load_tree<P: ObjectProvider>(
    provider: &P,
    name: &str,
) -> Result<store_tree::Tree, ReduceError> {
    let value = read_value(provider, name, ObjectKind::Tree)?;
    store_tree::validate_tree(value).map_err(|_| ReduceError::CorruptObject(name.to_string()))
}

fn load_attribution<P: ObjectProvider>(
    provider: &P,
    name: &str,
) -> Result<store_diff::Attribution, ReduceError> {
    let value = read_value(provider, name, ObjectKind::Blob)?;
    store_diff::validate_attribution(value)
        .map_err(|_| ReduceError::CorruptObject(name.to_string()))
}

fn load_prompt<P: ObjectProvider>(provider: &P, name: &str) -> Result<String, ReduceError> {
    let payload = read_payload(provider, name, ObjectKind::Blob)?;
    String::from_utf8(payload).map_err(|_| ReduceError::CorruptObject(name.to_string()))
}

fn ancestor_snapshot<P: ObjectProvider>(
    provider: &P,
    name: &str,
) -> Result<Option<store_objects::Snapshot>, ReduceError> {
    if provider.object_bytes(name).is_none() {
        return Ok(None);
    }
    load_snapshot(provider, name).map(Some)
}

fn ancestor_event<P: ObjectProvider>(
    provider: &P,
    name: &str,
) -> Result<Option<store_objects::Event>, ReduceError> {
    if provider.object_bytes(name).is_none() {
        return Ok(None);
    }
    load_event(provider, name).map(Some)
}

fn head_snapshot<P: ObjectProvider>(
    provider: &P,
) -> Result<Option<store_objects::Snapshot>, ReduceError> {
    match provider.head_snapshot_hash() {
        Some(name) => load_snapshot(provider, &name).map(Some),
        None => Ok(None),
    }
}

fn head_module_state<P: ObjectProvider>(
    provider: &P,
    module: &str,
) -> Result<Option<store_objects::ModuleState>, ReduceError> {
    let Some(snapshot) = head_snapshot(provider)? else {
        return Ok(None);
    };
    let Some(entry) = snapshot.root.get(module) else {
        return Ok(None);
    };
    load_module_state(provider, &entry.module_state).map(Some)
}

fn collect_tree_objects<P: ObjectProvider>(
    provider: &P,
    root: Option<&str>,
    objects: &mut BTreeMap<String, store_tree::Tree>,
) -> Result<(), ReduceError> {
    let Some(name) = root else {
        return Ok(());
    };
    if objects.contains_key(name) {
        return Ok(());
    }
    let tree = load_tree(provider, name)?;
    objects.insert(name.to_string(), tree.clone());
    for entry in &tree.entries {
        if entry.kind == store_tree::EntryKind::Dir {
            collect_tree_objects(provider, Some(&entry.hash), objects)?;
        }
    }
    Ok(())
}

fn snapshot_tree_root<P: ObjectProvider>(
    provider: &P,
    snapshot: &store_objects::Snapshot,
    module: &str,
    target: &str,
) -> Result<Option<String>, ReduceError> {
    let Some(entry) = snapshot.root.get(module) else {
        return Ok(None);
    };
    let state = load_module_state(provider, &entry.module_state)?;
    Ok(state
        .targets
        .get(target)
        .map(|artifacts| artifacts.generated_tree.clone()))
}

struct ResolvedSide {
    index: store_blocks::BlockIndex,
    prompt: String,
    attribution: store_diff::Attribution,
    tree_root: Option<String>,
}

fn empty_attribution(module: &str, target: &str) -> store_diff::Attribution {
    store_diff::Attribution {
        module: module.to_string(),
        target: target.to_string(),
        entries: Vec::new(),
    }
}

fn resolve_side<P: ObjectProvider>(
    provider: &P,
    state: &store_objects::ModuleState,
    module: &str,
    target: &str,
) -> Result<ResolvedSide, ReduceError> {
    let index = load_block_index(provider, &state.block_index)?;
    let prompt = load_prompt(provider, &state.prompt_blob)?;
    let artifacts = state.targets.get(target);
    let attribution = match artifacts.and_then(|found| found.attribution.as_ref()) {
        Some(name) => load_attribution(provider, name)?,
        None => empty_attribution(module, target),
    };
    let tree_root = artifacts.map(|found| found.generated_tree.clone());
    Ok(ResolvedSide {
        index,
        prompt,
        attribution,
        tree_root,
    })
}

fn empty_block_index() -> store_blocks::BlockIndex {
    store_blocks::BlockIndex {
        seg_version: store_blocks::SEG_VERSION,
        atoms: Vec::new(),
        sub_spans: Vec::new(),
    }
}

fn prompt_side_of<P: ObjectProvider>(
    provider: &P,
    state: Option<&store_objects::StateRef>,
) -> Result<(store_blocks::BlockIndex, String), ReduceError> {
    match state {
        Some(store_objects::StateRef::State(name)) => {
            let resolved = load_module_state(provider, name)?;
            let index = load_block_index(provider, &resolved.block_index)?;
            let prompt = load_prompt(provider, &resolved.prompt_blob)?;
            Ok((index, prompt))
        }
        _ => Ok((empty_block_index(), String::new())),
    }
}

fn concrete_state(state: Option<&store_objects::StateRef>) -> Option<String> {
    match state {
        Some(store_objects::StateRef::State(name)) => Some(name.clone()),
        _ => None,
    }
}

fn is_unknown(state: Option<&store_objects::StateRef>) -> bool {
    matches!(state, Some(store_objects::StateRef::Unknown))
}

fn module_event_chain<P: ObjectProvider>(
    provider: &P,
    module: &str,
) -> Result<Vec<store_objects::Event>, ReduceError> {
    let Some(snapshot) = head_snapshot(provider)? else {
        return Ok(Vec::new());
    };
    let Some(entry) = snapshot.root.get(module) else {
        return Ok(Vec::new());
    };
    if is_genesis_sentinel(&entry.event_head) {
        return Ok(Vec::new());
    }
    let mut chain = Vec::new();
    let mut current = load_event(provider, &entry.event_head)?;
    loop {
        let next = match current.parents.first() {
            Some(name) => ancestor_event(provider, name)?,
            None => None,
        };
        chain.push(current);
        match next {
            Some(event) => current = event,
            None => break,
        }
    }
    Ok(chain)
}

/// Classify a module's target at HEAD against the caller's observation of the
/// working tree, by the pinned precedence the reducer fixes.
pub fn classify<P: ObjectProvider>(
    provider: &P,
    module: &str,
    target: &str,
    observed: &Observed,
) -> Result<Classification, ReduceError> {
    let Some(snapshot) = head_snapshot(provider)? else {
        return Ok(Classification::NeverGenerated);
    };
    let Some(entry) = snapshot.root.get(module) else {
        return Ok(Classification::NeverGenerated);
    };
    let state = load_module_state(provider, &entry.module_state)?;
    let Some(artifacts) = state.targets.get(target) else {
        return Ok(Classification::NeverGenerated);
    };

    if is_genesis_sentinel(&entry.event_head) {
        return Ok(Classification::CurrentStateOnly);
    }

    let event = load_event(provider, &entry.event_head)?;
    match &event.payload {
        store_objects::EventPayload::Gen(fields)
            if fields.outcome == store_objects::GenOutcome::Interrupted =>
        {
            return Ok(Classification::Interrupted);
        }
        store_objects::EventPayload::Derivation(fields)
            if fields.outcome == store_objects::DerivationOutcome::Interrupted =>
        {
            return Ok(Classification::Interrupted);
        }
        store_objects::EventPayload::Move(_) => return Ok(Classification::Moved),
        store_objects::EventPayload::Reword(_) => return Ok(Classification::Reworded),
        _ => {}
    }

    if observed.prompt_blob.as_deref() != Some(state.prompt_blob.as_str()) {
        return Ok(Classification::PromptStale);
    }
    if observed.generated_tree.as_deref() != Some(artifacts.generated_tree.as_str()) {
        return Ok(Classification::Drifted);
    }
    if artifacts.attribution.is_none() {
        return Ok(Classification::Unattributed);
    }
    Ok(Classification::Clean)
}

/// The module's prompt bytes at HEAD, exactly as stored, or `None` when HEAD
/// does not carry the module.
pub fn prompt_bytes_at_head<P: ObjectProvider>(
    provider: &P,
    module: &str,
) -> Result<Option<Vec<u8>>, ReduceError> {
    let Some(state) = head_module_state(provider, module)? else {
        return Ok(None);
    };
    let payload = read_payload(provider, &state.prompt_blob, ObjectKind::Blob)?;
    Ok(Some(payload))
}

/// The change bundle between a baseline state and HEAD, or full mode when
/// there is no baseline to diff against.
pub fn bundle_since<P: ObjectProvider>(
    provider: &P,
    module: &str,
    target: &str,
    baseline: Option<&store_objects::StateRef>,
) -> Result<BundleQuery, ReduceError> {
    let old_name = match baseline {
        None => {
            return Ok(BundleQuery {
                mode: BundleMode::Full,
                bundle: None,
            })
        }
        Some(store_objects::StateRef::Unknown) => return Err(ReduceError::UnsupportedForLegacy),
        Some(store_objects::StateRef::State(name)) => name,
    };

    let Some(new_state) = head_module_state(provider, module)? else {
        return Ok(BundleQuery {
            mode: BundleMode::Full,
            bundle: None,
        });
    };
    let old_state = load_module_state(provider, old_name)?;

    let old_side = resolve_side(provider, &old_state, module, target)?;
    let new_side = resolve_side(provider, &new_state, module, target)?;

    let mut tree_objects = BTreeMap::new();
    collect_tree_objects(provider, old_side.tree_root.as_deref(), &mut tree_objects)?;
    collect_tree_objects(provider, new_side.tree_root.as_deref(), &mut tree_objects)?;

    let prompt_changes = store_diff::diff_prompt(
        &old_side.index,
        &old_side.prompt,
        &new_side.index,
        &new_side.prompt,
    );
    let bundle = store_diff::build_bundle(
        module,
        &prompt_changes,
        &old_side.index,
        &old_side.attribution,
        &new_side.index,
        &new_side.attribution,
        old_side.tree_root.as_deref(),
        new_side.tree_root.as_deref(),
        &tree_objects,
    )
    .map_err(|_| ReduceError::CorruptObject(old_name.to_string()))?;

    Ok(BundleQuery {
        mode: BundleMode::Diff,
        bundle: Some(bundle),
    })
}

/// Every step at which a generated path changed, head-first.
pub fn file_history<P: ObjectProvider>(
    provider: &P,
    module: &str,
    target: &str,
    path: &str,
) -> Result<Vec<FileHistoryEntry>, ReduceError> {
    let Some(mut current) = head_snapshot(provider)? else {
        return Ok(Vec::new());
    };
    let mut entries = Vec::new();
    loop {
        let parent = match current.parents.first() {
            Some(name) => ancestor_snapshot(provider, name)?,
            None => None,
        };
        let new_root = snapshot_tree_root(provider, &current, module, target)?;
        let old_root = match &parent {
            Some(found) => snapshot_tree_root(provider, found, module, target)?,
            None => None,
        };

        let mut objects = BTreeMap::new();
        collect_tree_objects(provider, old_root.as_deref(), &mut objects)?;
        collect_tree_objects(provider, new_root.as_deref(), &mut objects)?;
        let changes = store_tree::diff_trees(old_root.as_deref(), new_root.as_deref(), &objects)
            .map_err(|_| {
                ReduceError::CorruptObject(new_root.clone().unwrap_or_else(|| module.to_string()))
            })?;

        for change in &changes {
            if let Some(entry) = project_change(change, current.seq, path) {
                entries.push(entry);
            }
        }

        match parent {
            Some(found) => current = found,
            None => break,
        }
    }
    Ok(entries)
}

fn project_change(
    change: &store_tree::TreeChange,
    seq: u64,
    wanted: &str,
) -> Option<FileHistoryEntry> {
    match change {
        store_tree::TreeChange::Added { path, hash, .. } if path == wanted => {
            Some(FileHistoryEntry {
                seq,
                change: store_diff::ChangeKind::Added,
                path: path.clone(),
                old_hash: None,
                new_hash: Some(hash.clone()),
            })
        }
        store_tree::TreeChange::Removed { path, hash, .. } if path == wanted => {
            Some(FileHistoryEntry {
                seq,
                change: store_diff::ChangeKind::Removed,
                path: path.clone(),
                old_hash: Some(hash.clone()),
                new_hash: None,
            })
        }
        store_tree::TreeChange::Modified {
            path,
            old_hash,
            new_hash,
            ..
        } if path == wanted => Some(FileHistoryEntry {
            seq,
            change: store_diff::ChangeKind::Modified,
            path: path.clone(),
            old_hash: Some(old_hash.clone()),
            new_hash: Some(new_hash.clone()),
        }),
        _ => None,
    }
}

/// The event committed at the given global ordinal, or `None` when no snapshot
/// on the retained spine committed it.
pub fn event_by_ordinal<P: ObjectProvider>(
    provider: &P,
    ordinal: u64,
) -> Result<Option<store_objects::Event>, ReduceError> {
    if ordinal == 0 {
        return Ok(None);
    }
    let Some(mut current) = head_snapshot(provider)? else {
        return Ok(None);
    };
    if ordinal > current.seq {
        return Ok(None);
    }
    while current.seq != ordinal {
        let parent = match current.parents.first() {
            Some(name) => ancestor_snapshot(provider, name)?,
            None => None,
        };
        match parent {
            Some(found) => current = found,
            None => return Ok(None),
        }
    }
    for entry in current.root.values() {
        if is_genesis_sentinel(&entry.event_head) {
            continue;
        }
        let event = load_event(provider, &entry.event_head)?;
        if event.ordinal == ordinal {
            return Ok(Some(event));
        }
    }
    Ok(None)
}

/// The prompt-side diff between one event's before and after states, marked
/// partial when a side is the `unknown` sentinel.
pub fn prompt_diff_of<P: ObjectProvider>(
    provider: &P,
    event: &store_objects::Event,
) -> Result<PromptDiff, ReduceError> {
    if is_unknown(event.state_before.as_ref()) || is_unknown(event.state_after.as_ref()) {
        return Ok(PromptDiff {
            legacy_partial: true,
            changes: Vec::new(),
        });
    }
    let (old_index, old_prompt) = prompt_side_of(provider, event.state_before.as_ref())?;
    let (new_index, new_prompt) = prompt_side_of(provider, event.state_after.as_ref())?;
    let changes = store_diff::diff_prompt(&old_index, &old_prompt, &new_index, &new_prompt);
    Ok(PromptDiff {
        legacy_partial: false,
        changes,
    })
}

/// The head generated tree root and object for a target: the exact baseline a
/// drift check diffs against.
pub fn drift_baseline<P: ObjectProvider>(
    provider: &P,
    module: &str,
    target: &str,
) -> Result<DriftBaseline, ReduceError> {
    let Some(snapshot) = head_snapshot(provider)? else {
        return Err(ReduceError::MissingObject(module.to_string()));
    };
    let Some(entry) = snapshot.root.get(module) else {
        return Err(ReduceError::MissingObject(module.to_string()));
    };
    let state = load_module_state(provider, &entry.module_state)?;
    let Some(artifacts) = state.targets.get(target) else {
        return Err(ReduceError::MissingObject(entry.module_state.clone()));
    };
    let tree = load_tree(provider, &artifacts.generated_tree)?;
    Ok(DriftBaseline {
        generated_tree: artifacts.generated_tree.clone(),
        tree,
    })
}

/// The head generated tree for a module's target, or `None` when HEAD carries
/// no such tree.
pub fn tree_at<P: ObjectProvider>(
    provider: &P,
    module: &str,
    target: &str,
) -> Result<Option<store_tree::Tree>, ReduceError> {
    let Some(state) = head_module_state(provider, module)? else {
        return Ok(None);
    };
    let Some(artifacts) = state.targets.get(target) else {
        return Ok(None);
    };
    load_tree(provider, &artifacts.generated_tree).map(Some)
}

/// The resolved view of one arbitrary state for one target: its prompt body and
/// its generated tree objects, explicitly partial over the `unknown` sentinel.
pub fn state_view<P: ObjectProvider>(
    provider: &P,
    state: Option<&store_objects::StateRef>,
    target: &str,
) -> Result<StateView, ReduceError> {
    let empty = StateView {
        legacy_partial: false,
        prompt_blob: None,
        prompt: String::new(),
        generated_tree: None,
        tree_objects: BTreeMap::new(),
    };
    let name = match state {
        Some(store_objects::StateRef::Unknown) => {
            return Ok(StateView {
                legacy_partial: true,
                ..empty
            })
        }
        None => return Ok(empty),
        Some(store_objects::StateRef::State(name)) => name,
    };

    let resolved = load_module_state(provider, name)?;
    let prompt = load_prompt(provider, &resolved.prompt_blob)?;
    let generated_tree = resolved
        .targets
        .get(target)
        .map(|artifacts| artifacts.generated_tree.clone());
    let mut tree_objects = BTreeMap::new();
    collect_tree_objects(provider, generated_tree.as_deref(), &mut tree_objects)?;

    Ok(StateView {
        legacy_partial: false,
        prompt_blob: Some(resolved.prompt_blob),
        prompt,
        generated_tree,
        tree_objects,
    })
}

/// The module's move events, head-first along its event chain.
pub fn move_records<P: ObjectProvider>(
    provider: &P,
    module: &str,
) -> Result<Vec<store_objects::Event>, ReduceError> {
    Ok(module_event_chain(provider, module)?
        .into_iter()
        .filter(|event| matches!(event.payload, store_objects::EventPayload::Move(_)))
        .collect())
}

/// The module's reword events, head-first along its event chain.
pub fn reword_chain<P: ObjectProvider>(
    provider: &P,
    module: &str,
) -> Result<Vec<store_objects::Event>, ReduceError> {
    Ok(module_event_chain(provider, module)?
        .into_iter()
        .filter(|event| matches!(event.payload, store_objects::EventPayload::Reword(_)))
        .collect())
}

/// The module's event chain as nodes, head-first, each marked with whether its
/// states could be materialized.
pub fn event_graph<P: ObjectProvider>(
    provider: &P,
    module: &str,
) -> Result<Vec<EventNode>, ReduceError> {
    Ok(module_event_chain(provider, module)?
        .into_iter()
        .map(|event| {
            let materialized =
                !is_unknown(event.state_before.as_ref()) && !is_unknown(event.state_after.as_ref());
            let state_before = concrete_state(event.state_before.as_ref());
            let state_after = concrete_state(event.state_after.as_ref());
            EventNode {
                event,
                materialized,
                state_before,
                state_after,
            }
        })
        .collect())
}
