//! Store diff: hierarchical prompt alignment, attribution ownership, and the LLM bundle.
//!
//! The pure diff engine of the NAPL content-addressed store: the structural
//! comparison of two module-state prompt sides that produces the compact change
//! bundle an agent, the reword judge, and the audit consumer read. Pure: no
//! filesystem, no I/O, no clocks, no randomness.

use crate::{store_blocks, store_hash, store_tree};
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[cfg(test)]
mod tests;

/// Whether a block or a generated file was added, removed, or modified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChangeKind {
    /// Present on the new side only.
    #[serde(rename = "added")]
    Added,
    /// Present on the old side only.
    #[serde(rename = "removed")]
    Removed,
    /// Present on both sides with differing content.
    #[serde(rename = "modified")]
    Modified,
}

/// Which level of the two-level block index a block belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlockLevel {
    /// A first-level structural atom.
    #[serde(rename = "atom")]
    Atom,
    /// A second-level sentence sub-span inside an atom.
    #[serde(rename = "subSpan")]
    SubSpan,
}

/// One side of a changed block: an occurrence's snapshot-local identity, its
/// exact bytes, and its line span.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OccurrenceSide {
    /// The atom the occurrence lives in: its own index at atom level, or the
    /// enclosing atom's index at sub-span level.
    #[serde(rename = "atomIndex")]
    pub atom_index: u32,
    /// Present only at sub-span level: the sub-span's index within its parent
    /// atom.
    #[serde(rename = "subIndex", skip_serializing_if = "Option::is_none")]
    pub sub_index: Option<u32>,
    /// The occurrence's content hash, copied from the block index verbatim.
    #[serde(rename = "contentHash")]
    pub content_hash: String,
    /// The occurrence's exact bytes, the prompt slice of the record's byte
    /// range.
    #[serde(rename = "text")]
    pub text: String,
    /// The occurrence's first one-based line number.
    #[serde(rename = "lineStart")]
    pub line_start: u32,
    /// The occurrence's last one-based line number, inclusive.
    #[serde(rename = "lineEnd")]
    pub line_end: u32,
}

/// One prompt-side change: a labelled block with its old and new occurrences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangedBlock {
    #[serde(rename = "change")]
    pub change: ChangeKind,
    #[serde(rename = "level")]
    pub level: BlockLevel,
    /// The old-version occurrence, `None` exactly for an added block.
    #[serde(rename = "old", skip_serializing_if = "Option::is_none")]
    pub old: Option<OccurrenceSide>,
    /// The new-version occurrence, `None` exactly for a removed block.
    #[serde(rename = "new", skip_serializing_if = "Option::is_none")]
    pub new: Option<OccurrenceSide>,
}

/// The occurrence an ownership record attributes a generated region to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnerRef {
    /// Atom-level or sub-span-level ownership.
    #[serde(rename = "level")]
    pub level: BlockLevel,
    /// The owning atom's index.
    #[serde(rename = "atomIndex")]
    pub atom_index: u32,
    /// Present exactly at sub-span level.
    #[serde(rename = "subIndex", skip_serializing_if = "Option::is_none")]
    pub sub_index: Option<u32>,
}

/// One attribution link resolved against a block index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnershipRecord {
    /// The occurrence that owns the region.
    #[serde(rename = "owner")]
    pub owner: OwnerRef,
    /// The generated file path.
    #[serde(rename = "file")]
    pub file: String,
    /// The owned region's first one-based generated-file line.
    #[serde(rename = "lineStart")]
    pub line_start: u32,
    /// The owned region's last one-based generated-file line, inclusive.
    #[serde(rename = "lineEnd")]
    pub line_end: u32,
    /// The attribution entry's note.
    #[serde(rename = "note")]
    pub note: String,
}

/// One generated-file change projected from a `store_tree::TreeChange`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodeChange {
    #[serde(rename = "change")]
    pub change: ChangeKind,
    /// The full slash-joined leaf path.
    #[serde(rename = "path")]
    pub path: String,
    /// Present for an added or removed change.
    #[serde(rename = "hash", skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    /// Present for an added or removed change.
    #[serde(rename = "mode", skip_serializing_if = "Option::is_none")]
    pub mode: Option<u32>,
    /// Present for a modified change.
    #[serde(rename = "oldHash", skip_serializing_if = "Option::is_none")]
    pub old_hash: Option<String>,
    /// Present for a modified change.
    #[serde(rename = "oldMode", skip_serializing_if = "Option::is_none")]
    pub old_mode: Option<u32>,
    /// Present for a modified change.
    #[serde(rename = "newHash", skip_serializing_if = "Option::is_none")]
    pub new_hash: Option<String>,
    /// Present for a modified change.
    #[serde(rename = "newMode", skip_serializing_if = "Option::is_none")]
    pub new_mode: Option<u32>,
}

/// One attribution entry, keyed to a prompt line range, matching the on-disk
/// shape exactly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnershipEntry {
    /// The inclusive one-based prompt line range this entry attributes.
    #[serde(rename = "promptLines")]
    pub prompt_lines: [u32; 2],
    /// The generated file.
    #[serde(rename = "file")]
    pub file: String,
    /// The inclusive one-based generated-file line range.
    #[serde(rename = "lines")]
    pub lines: [u32; 2],
    /// The human note.
    #[serde(rename = "note")]
    pub note: String,
}

/// One target's attribution document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attribution {
    #[serde(rename = "module")]
    pub module: String,
    #[serde(rename = "target")]
    pub target: String,
    #[serde(rename = "entries")]
    pub entries: Vec<OwnershipEntry>,
}

/// The assembled diff bundle for one module, labelling old ownership, new
/// ownership, and unowned code changes distinctly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    #[serde(rename = "module")]
    pub module: String,
    /// The prompt-side changes in emission order.
    #[serde(rename = "promptChanges")]
    pub prompt_changes: Vec<ChangedBlock>,
    /// Generated regions a changed block owned on the old side and whose file
    /// actually changed.
    #[serde(rename = "ownedOld")]
    pub owned_old: Vec<OwnershipRecord>,
    /// The same on the new side.
    #[serde(rename = "ownedNew")]
    pub owned_new: Vec<OwnershipRecord>,
    /// Code changes owned by no changed prompt block.
    #[serde(rename = "unowned")]
    pub unowned: Vec<CodeChange>,
}

/// Why a diff operation failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreDiffError {
    /// A structural or type failure surfaced by serde, carrying its message.
    Malformed(String),
    /// An occurrence-side `contentHash` that is not sixty-four lowercase hex.
    MalformedHash,
    /// A changed block whose `change` label disagrees with the presence of its
    /// two sides.
    InconsistentChange,
    /// An owner whose `level` disagrees with the presence of its `subIndex`.
    InconsistentOwner,
    /// A line range whose start exceeds its end.
    InvalidLineRange,
    /// A tree root or subtree the tree diff needed but the supplied object map
    /// did not contain.
    MissingObject,
}

/// Project a `store_tree::TreeChange` into a `CodeChange`: an added or removed
/// change carries `hash` and `mode`, a modified change carries the four old and
/// new fields.
pub fn code_change_from_tree(change: &store_tree::TreeChange) -> CodeChange {
    match change {
        store_tree::TreeChange::Added { path, hash, mode } => CodeChange {
            change: ChangeKind::Added,
            path: path.clone(),
            hash: Some(hash.clone()),
            mode: Some(*mode),
            old_hash: None,
            old_mode: None,
            new_hash: None,
            new_mode: None,
        },
        store_tree::TreeChange::Removed { path, hash, mode } => CodeChange {
            change: ChangeKind::Removed,
            path: path.clone(),
            hash: Some(hash.clone()),
            mode: Some(*mode),
            old_hash: None,
            old_mode: None,
            new_hash: None,
            new_mode: None,
        },
        store_tree::TreeChange::Modified {
            path,
            old_hash,
            old_mode,
            new_hash,
            new_mode,
        } => CodeChange {
            change: ChangeKind::Modified,
            path: path.clone(),
            hash: None,
            mode: None,
            old_hash: Some(old_hash.clone()),
            old_mode: Some(*old_mode),
            new_hash: Some(new_hash.clone()),
            new_mode: Some(*new_mode),
        },
    }
}

/// Deserialize a JSON value into an `Attribution` and check that every entry's
/// `promptLines` and `lines` are ascending.
pub fn validate_attribution(value: Value) -> Result<Attribution, StoreDiffError> {
    let attribution: Attribution = serde_json::from_value(value)
        .map_err(|error| StoreDiffError::Malformed(error.to_string()))?;

    for entry in &attribution.entries {
        if entry.prompt_lines[0] > entry.prompt_lines[1] || entry.lines[0] > entry.lines[1] {
            return Err(StoreDiffError::InvalidLineRange);
        }
    }

    Ok(attribution)
}

/// Deserialize a JSON value into a `Bundle` and apply the semantic checks,
/// returning the first failure: occurrence-side hash shape, occurrence-side
/// line range, change-label consistency, then owner-level consistency.
pub fn validate_bundle(value: Value) -> Result<Bundle, StoreDiffError> {
    let bundle: Bundle =
        serde_json::from_value(value).map_err(|error| StoreDiffError::Malformed(error.to_string()))?;

    for block in &bundle.prompt_changes {
        for side in [block.old.as_ref(), block.new.as_ref()].into_iter().flatten() {
            if !is_hash(&side.content_hash) {
                return Err(StoreDiffError::MalformedHash);
            }
            if side.line_start > side.line_end {
                return Err(StoreDiffError::InvalidLineRange);
            }
        }
        let consistent = match block.change {
            ChangeKind::Added => block.old.is_none() && block.new.is_some(),
            ChangeKind::Removed => block.old.is_some() && block.new.is_none(),
            ChangeKind::Modified => block.old.is_some() && block.new.is_some(),
        };
        if !consistent {
            return Err(StoreDiffError::InconsistentChange);
        }
    }

    for record in bundle.owned_old.iter().chain(bundle.owned_new.iter()) {
        let consistent = match record.owner.level {
            BlockLevel::Atom => record.owner.sub_index.is_none(),
            BlockLevel::SubSpan => record.owner.sub_index.is_some(),
        };
        if !consistent {
            return Err(StoreDiffError::InconsistentOwner);
        }
    }

    Ok(bundle)
}

/// Diff two prompt sides hierarchically: align atoms, then align sub-spans
/// inside a corresponding atom pair when both atoms are sub-span-reliable, and
/// return the changed blocks in emission order.
pub fn diff_prompt(
    old_index: &store_blocks::BlockIndex,
    old_prompt: &str,
    new_index: &store_blocks::BlockIndex,
    new_prompt: &str,
) -> Vec<ChangedBlock> {
    let old_tokens: Vec<&str> = old_index
        .atoms
        .iter()
        .map(|atom| atom.content_hash.as_str())
        .collect();
    let new_tokens: Vec<&str> = new_index
        .atoms
        .iter()
        .map(|atom| atom.content_hash.as_str())
        .collect();

    let mut blocks = Vec::new();
    for op in align(&old_tokens, &new_tokens) {
        match op {
            AlignOp::Unchanged => {}
            AlignOp::Added { new_index: index } => blocks.push(ChangedBlock {
                change: ChangeKind::Added,
                level: BlockLevel::Atom,
                old: None,
                new: Some(atom_side(&new_index.atoms[index], new_prompt)),
            }),
            AlignOp::Removed { old_index: index } => blocks.push(ChangedBlock {
                change: ChangeKind::Removed,
                level: BlockLevel::Atom,
                old: Some(atom_side(&old_index.atoms[index], old_prompt)),
                new: None,
            }),
            AlignOp::Modified {
                old_index: old_at,
                new_index: new_at,
            } => {
                let old_atom = &old_index.atoms[old_at];
                let new_atom = &new_index.atoms[new_at];
                let old_subs = sub_spans_of(old_index, old_atom.atom_index);
                let new_subs = sub_spans_of(new_index, new_atom.atom_index);
                if old_subs.len() >= 2 && new_subs.len() >= 2 {
                    blocks.extend(diff_sub_spans(&old_subs, old_prompt, &new_subs, new_prompt));
                } else {
                    blocks.push(ChangedBlock {
                        change: ChangeKind::Modified,
                        level: BlockLevel::Atom,
                        old: Some(atom_side(old_atom, old_prompt)),
                        new: Some(atom_side(new_atom, new_prompt)),
                    });
                }
            }
        }
    }
    blocks
}

/// Resolve an attribution document against a block index into ownership
/// records, coarsening to the enclosing atom when a line range cannot uniquely
/// select one sentence.
pub fn resolve_ownership(
    index: &store_blocks::BlockIndex,
    attribution: &Attribution,
) -> Vec<OwnershipRecord> {
    let mut records = Vec::new();

    for entry in &attribution.entries {
        let start = entry.prompt_lines[0];
        let end = entry.prompt_lines[1];

        let overlapping: Vec<&store_blocks::SubSpanRecord> = index
            .sub_spans
            .iter()
            .filter(|sub| overlaps(sub.line_start, sub.line_end, start, end))
            .collect();

        if overlapping.len() == 1 {
            let sub = overlapping[0];
            records.push(record_for(
                OwnerRef {
                    level: BlockLevel::SubSpan,
                    atom_index: sub.parent_atom_index,
                    sub_index: Some(sub.sub_index),
                },
                entry,
            ));
            continue;
        }

        if overlapping.len() >= 2 {
            let parents: BTreeSet<u32> = overlapping
                .iter()
                .map(|sub| sub.parent_atom_index)
                .collect();
            for parent in parents {
                records.push(record_for(
                    OwnerRef {
                        level: BlockLevel::Atom,
                        atom_index: parent,
                        sub_index: None,
                    },
                    entry,
                ));
            }
            continue;
        }

        for atom in index
            .atoms
            .iter()
            .filter(|atom| overlaps(atom.line_start, atom.line_end, start, end))
        {
            records.push(record_for(
                OwnerRef {
                    level: BlockLevel::Atom,
                    atom_index: atom.atom_index,
                    sub_index: None,
                },
                entry,
            ));
        }
    }

    records
}

/// Assemble the bundle from the prompt changes, the generated-tree diff, and
/// the two ownership sides.
#[allow(clippy::too_many_arguments)]
pub fn build_bundle(
    module: &str,
    prompt_changes: &[ChangedBlock],
    old_index: &store_blocks::BlockIndex,
    old_attribution: &Attribution,
    new_index: &store_blocks::BlockIndex,
    new_attribution: &Attribution,
    old_tree_root: Option<&str>,
    new_tree_root: Option<&str>,
    tree_objects: &BTreeMap<String, store_tree::Tree>,
) -> Result<Bundle, StoreDiffError> {
    let tree_changes = store_tree::diff_trees(old_tree_root, new_tree_root, tree_objects)
        .map_err(|_| StoreDiffError::MissingObject)?;
    let code_changes: Vec<CodeChange> = tree_changes.iter().map(code_change_from_tree).collect();
    let changed_files: BTreeSet<&str> = code_changes
        .iter()
        .map(|change| change.path.as_str())
        .collect();

    let owned_old: Vec<OwnershipRecord> = resolve_ownership(old_index, old_attribution)
        .into_iter()
        .filter(|record| {
            changed_files.contains(record.file.as_str())
                && prompt_changes
                    .iter()
                    .filter_map(|block| block.old.as_ref())
                    .any(|side| owner_matches(&record.owner, side))
        })
        .collect();

    let owned_new: Vec<OwnershipRecord> = resolve_ownership(new_index, new_attribution)
        .into_iter()
        .filter(|record| {
            changed_files.contains(record.file.as_str())
                && prompt_changes
                    .iter()
                    .filter_map(|block| block.new.as_ref())
                    .any(|side| owner_matches(&record.owner, side))
        })
        .collect();

    let owned_files: BTreeSet<&str> = owned_old
        .iter()
        .chain(owned_new.iter())
        .map(|record| record.file.as_str())
        .collect();

    let unowned: Vec<CodeChange> = code_changes
        .iter()
        .filter(|change| !owned_files.contains(change.path.as_str()))
        .cloned()
        .collect();

    Ok(Bundle {
        module: module.to_string(),
        prompt_changes: prompt_changes.to_vec(),
        owned_old,
        owned_new,
        unowned,
    })
}

/// The bundle's blob payload: the canonical JSON of its serialized value.
pub fn bundle_bytes(bundle: &Bundle) -> Vec<u8> {
    let value = serde_json::to_value(bundle).expect("a bundle always serializes");
    store_hash::canonical_json(&value)
}

/// The bundle's blob object name over its canonical bytes.
pub fn bundle_blob_name(bundle: &Bundle) -> String {
    store_hash::object_name(store_hash::ObjectKind::Blob, &bundle_bytes(bundle))
}

enum AlignOp {
    Unchanged,
    Modified { old_index: usize, new_index: usize },
    Removed { old_index: usize },
    Added { new_index: usize },
}

fn is_hash(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn overlaps(a_start: u32, a_end: u32, b_start: u32, b_end: u32) -> bool {
    a_start <= b_end && b_start <= a_end
}

fn record_for(owner: OwnerRef, entry: &OwnershipEntry) -> OwnershipRecord {
    OwnershipRecord {
        owner,
        file: entry.file.clone(),
        line_start: entry.lines[0],
        line_end: entry.lines[1],
        note: entry.note.clone(),
    }
}

fn owner_matches(owner: &OwnerRef, side: &OccurrenceSide) -> bool {
    if owner.atom_index != side.atom_index {
        return false;
    }
    match (owner.sub_index, side.sub_index) {
        (Some(owned), Some(seen)) => owned == seen,
        _ => true,
    }
}

fn slice_text(prompt: &str, byte_start: u32, byte_end: u32) -> String {
    prompt
        .get(byte_start as usize..byte_end as usize)
        .unwrap_or("")
        .to_string()
}

fn atom_side(atom: &store_blocks::AtomRecord, prompt: &str) -> OccurrenceSide {
    OccurrenceSide {
        atom_index: atom.atom_index,
        sub_index: None,
        content_hash: atom.content_hash.clone(),
        text: slice_text(prompt, atom.byte_start, atom.byte_end),
        line_start: atom.line_start,
        line_end: atom.line_end,
    }
}

fn sub_span_side(sub: &store_blocks::SubSpanRecord, prompt: &str) -> OccurrenceSide {
    OccurrenceSide {
        atom_index: sub.parent_atom_index,
        sub_index: Some(sub.sub_index),
        content_hash: sub.content_hash.clone(),
        text: slice_text(prompt, sub.byte_start, sub.byte_end),
        line_start: sub.line_start,
        line_end: sub.line_end,
    }
}

fn sub_spans_of(
    index: &store_blocks::BlockIndex,
    atom_index: u32,
) -> Vec<&store_blocks::SubSpanRecord> {
    let mut subs: Vec<&store_blocks::SubSpanRecord> = index
        .sub_spans
        .iter()
        .filter(|sub| sub.parent_atom_index == atom_index)
        .collect();
    subs.sort_by_key(|sub| sub.sub_index);
    subs
}

fn diff_sub_spans(
    old_subs: &[&store_blocks::SubSpanRecord],
    old_prompt: &str,
    new_subs: &[&store_blocks::SubSpanRecord],
    new_prompt: &str,
) -> Vec<ChangedBlock> {
    let old_tokens: Vec<&str> = old_subs
        .iter()
        .map(|sub| sub.content_hash.as_str())
        .collect();
    let new_tokens: Vec<&str> = new_subs
        .iter()
        .map(|sub| sub.content_hash.as_str())
        .collect();

    let mut blocks = Vec::new();
    for op in align(&old_tokens, &new_tokens) {
        match op {
            AlignOp::Unchanged => {}
            AlignOp::Added { new_index } => blocks.push(ChangedBlock {
                change: ChangeKind::Added,
                level: BlockLevel::SubSpan,
                old: None,
                new: Some(sub_span_side(new_subs[new_index], new_prompt)),
            }),
            AlignOp::Removed { old_index } => blocks.push(ChangedBlock {
                change: ChangeKind::Removed,
                level: BlockLevel::SubSpan,
                old: Some(sub_span_side(old_subs[old_index], old_prompt)),
                new: None,
            }),
            AlignOp::Modified {
                old_index,
                new_index,
            } => blocks.push(ChangedBlock {
                change: ChangeKind::Modified,
                level: BlockLevel::SubSpan,
                old: Some(sub_span_side(old_subs[old_index], old_prompt)),
                new: Some(sub_span_side(new_subs[new_index], new_prompt)),
            }),
        }
    }
    blocks
}

fn align(old: &[&str], new: &[&str]) -> Vec<AlignOp> {
    let anchors = lcs_anchors(old, new);
    let mut ops = Vec::new();
    let mut old_cursor = 0usize;
    let mut new_cursor = 0usize;

    for (old_index, new_index) in anchors {
        emit_gap(old_cursor, old_index, new_cursor, new_index, &mut ops);
        ops.push(AlignOp::Unchanged);
        old_cursor = old_index + 1;
        new_cursor = new_index + 1;
    }
    emit_gap(old_cursor, old.len(), new_cursor, new.len(), &mut ops);

    ops
}

fn emit_gap(
    old_from: usize,
    old_to: usize,
    new_from: usize,
    new_to: usize,
    ops: &mut Vec<AlignOp>,
) {
    let old_len = old_to - old_from;
    let new_len = new_to - new_from;
    let paired = old_len.min(new_len);
    for offset in 0..paired {
        ops.push(AlignOp::Modified {
            old_index: old_from + offset,
            new_index: new_from + offset,
        });
    }
    for offset in paired..old_len {
        ops.push(AlignOp::Removed {
            old_index: old_from + offset,
        });
    }
    for offset in paired..new_len {
        ops.push(AlignOp::Added {
            new_index: new_from + offset,
        });
    }
}

fn lcs_anchors(old: &[&str], new: &[&str]) -> Vec<(usize, usize)> {
    let cols = new.len() + 1;
    let mut table = vec![0u32; (old.len() + 1) * cols];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            table[i * cols + j] = if old[i] == new[j] {
                table[(i + 1) * cols + j + 1] + 1
            } else {
                table[(i + 1) * cols + j].max(table[i * cols + j + 1])
            };
        }
    }

    let mut anchors = Vec::new();
    let mut i = 0usize;
    let mut j = 0usize;
    while i < old.len() && j < new.len() {
        if old[i] == new[j] {
            anchors.push((i, j));
            i += 1;
            j += 1;
        } else if table[(i + 1) * cols + j] >= table[i * cols + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    anchors
}
