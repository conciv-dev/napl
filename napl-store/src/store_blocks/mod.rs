//! Store block index: two-level prompt segmentation over the content-addressed store.
//!
//! The `block-index` object kind of the NAPL store, and the pure segmentation
//! that produces it: a first structural level of atoms tiling a prompt blob and
//! a second level of sentence sub-spans inside prose atoms. Pure: no
//! filesystem, no I/O, no clocks, no randomness.

use crate::{hash, store_hash};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[cfg(test)]
mod tests;

/// The current segmentation format version emitted by default.
pub const SEG_VERSION: u32 = 1;

const ABBREVIATIONS: [&str; 11] = [
    "etc", "vs", "cf", "al", "Mr", "Mrs", "Ms", "Dr", "St", "Fig", "No",
];

/// One prompt blob's two-level segmentation index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockIndex {
    /// The segmentation format version, versioned independently of the
    /// store-wide hash format version.
    #[serde(rename = "segVersion")]
    pub seg_version: u32,
    /// The first-level structural records in document order.
    #[serde(rename = "atoms")]
    pub atoms: Vec<AtomRecord>,
    /// The second-level sentence records, ordered by parent atom then
    /// sub-index.
    #[serde(rename = "subSpans")]
    pub sub_spans: Vec<SubSpanRecord>,
}

/// One first-level block: a frontmatter field or a markdown body block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AtomRecord {
    /// The atom's zero-based position in document order.
    #[serde(rename = "atomIndex")]
    pub atom_index: u32,
    /// The bare content digest of the atom's exact bytes.
    #[serde(rename = "contentHash")]
    pub content_hash: String,
    /// The inclusive start of the atom's half-open byte range.
    #[serde(rename = "byteStart")]
    pub byte_start: u32,
    /// The exclusive end of the atom's half-open byte range.
    #[serde(rename = "byteEnd")]
    pub byte_end: u32,
    /// The atom's first one-based line number.
    #[serde(rename = "lineStart")]
    pub line_start: u32,
    /// The atom's last one-based line number, inclusive.
    #[serde(rename = "lineEnd")]
    pub line_end: u32,
}

/// One second-level sentence span anchored to its enclosing atom.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubSpanRecord {
    /// The `atomIndex` of the enclosing atom.
    #[serde(rename = "parentAtomIndex")]
    pub parent_atom_index: u32,
    /// The sub-span's zero-based position within its parent atom.
    #[serde(rename = "subIndex")]
    pub sub_index: u32,
    /// The bare content digest of the sub-span's exact bytes.
    #[serde(rename = "contentHash")]
    pub content_hash: String,
    /// The inclusive start of the sub-span's half-open byte range.
    #[serde(rename = "byteStart")]
    pub byte_start: u32,
    /// The exclusive end of the sub-span's half-open byte range.
    #[serde(rename = "byteEnd")]
    pub byte_end: u32,
    /// The one-based line number of the sub-span's first byte.
    #[serde(rename = "lineStart")]
    pub line_start: u32,
    /// The one-based line number of the sub-span's last byte.
    #[serde(rename = "lineEnd")]
    pub line_end: u32,
}

/// Why a block-index failed validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreBlockError {
    /// A structural or type failure surfaced by serde.
    Malformed(String),
    /// A `contentHash` that is not sixty-four lowercase hex characters.
    MalformedHash,
    /// A `segVersion` below 1.
    InvalidSegVersion,
    /// A record whose start exceeds its end, in bytes or in lines.
    InvalidSpan,
    /// A sub-span whose `parentAtomIndex` names no atom.
    UnknownParentAtom,
    /// An atom whose `atomIndex` does not equal its zero-based position in the
    /// `atoms` array.
    NonSequentialAtomIndex,
    /// Atoms that do not tile the document contiguously, leaving a gap or an
    /// overlap.
    AtomsNotTiled,
    /// A sub-span whose `subIndex` does not equal its zero-based position
    /// within its parent atom's run of sub-spans.
    NonSequentialSubIndex,
    /// A sub-span whose byte range is not wholly within its parent atom's byte
    /// range.
    SubSpanOutsideParent,
    /// Sibling sub-spans of one atom that do not tile that atom's byte range
    /// exactly.
    SubSpansNotTiled,
}

/// Deserialize a JSON value into a `BlockIndex` and apply the semantic checks,
/// returning the first failure in the fixed order: segmentation version, hash
/// shape, span ordering, parent-atom resolution, atom occurrence indices, atom
/// tiling, sub-span occurrence indices, sub-span containment, then sub-span
/// tiling.
pub fn validate_block_index(value: Value) -> Result<BlockIndex, StoreBlockError> {
    let index: BlockIndex =
        serde_json::from_value(value).map_err(|error| StoreBlockError::Malformed(error.to_string()))?;

    if index.seg_version < 1 {
        return Err(StoreBlockError::InvalidSegVersion);
    }

    for atom in &index.atoms {
        if !is_well_formed_hash(&atom.content_hash) {
            return Err(StoreBlockError::MalformedHash);
        }
    }
    for sub_span in &index.sub_spans {
        if !is_well_formed_hash(&sub_span.content_hash) {
            return Err(StoreBlockError::MalformedHash);
        }
    }

    for atom in &index.atoms {
        if atom.byte_start > atom.byte_end || atom.line_start > atom.line_end {
            return Err(StoreBlockError::InvalidSpan);
        }
    }
    for sub_span in &index.sub_spans {
        if sub_span.byte_start > sub_span.byte_end || sub_span.line_start > sub_span.line_end {
            return Err(StoreBlockError::InvalidSpan);
        }
    }

    let atom_count = index.atoms.len() as u64;
    for sub_span in &index.sub_spans {
        if u64::from(sub_span.parent_atom_index) >= atom_count {
            return Err(StoreBlockError::UnknownParentAtom);
        }
    }

    for (position, atom) in index.atoms.iter().enumerate() {
        if u64::from(atom.atom_index) != position as u64 {
            return Err(StoreBlockError::NonSequentialAtomIndex);
        }
    }

    for (position, atom) in index.atoms.iter().enumerate() {
        let expected = match position.checked_sub(1) {
            Some(previous) => index.atoms[previous].byte_end,
            None => 0,
        };
        if atom.byte_start != expected {
            return Err(StoreBlockError::AtomsNotTiled);
        }
    }

    let mut run_position = 0u32;
    let mut run_parent: Option<u32> = None;
    for sub_span in &index.sub_spans {
        if run_parent != Some(sub_span.parent_atom_index) {
            run_parent = Some(sub_span.parent_atom_index);
            run_position = 0;
        }
        if sub_span.sub_index != run_position {
            return Err(StoreBlockError::NonSequentialSubIndex);
        }
        run_position += 1;
    }

    for sub_span in &index.sub_spans {
        let parent = &index.atoms[sub_span.parent_atom_index as usize];
        if sub_span.byte_start < parent.byte_start || sub_span.byte_end > parent.byte_end {
            return Err(StoreBlockError::SubSpanOutsideParent);
        }
    }

    for (position, sub_span) in index.sub_spans.iter().enumerate() {
        let parent = &index.atoms[sub_span.parent_atom_index as usize];
        let previous = position
            .checked_sub(1)
            .map(|earlier| &index.sub_spans[earlier])
            .filter(|earlier| earlier.parent_atom_index == sub_span.parent_atom_index);
        let expected_start = match previous {
            Some(earlier) => earlier.byte_end,
            None => parent.byte_start,
        };
        if sub_span.byte_start != expected_start {
            return Err(StoreBlockError::SubSpansNotTiled);
        }
        let ends_run = match index.sub_spans.get(position + 1) {
            Some(next) => next.parent_atom_index != sub_span.parent_atom_index,
            None => true,
        };
        if ends_run && sub_span.byte_end != parent.byte_end {
            return Err(StoreBlockError::SubSpansNotTiled);
        }
    }

    Ok(index)
}

/// The block-index object's content-addressed name: the `store_hash` object
/// name over the canonical JSON of the serialized value.
pub fn block_index_object_name(index: &BlockIndex) -> String {
    let value = serde_json::to_value(index).expect("block index serializes to JSON");
    store_hash::object_name(
        store_hash::ObjectKind::BlockIndex,
        &store_hash::canonical_json(&value),
    )
}

/// Segment a prompt into atoms and sentence sub-spans, deterministically,
/// tagging the result with the given segmentation version. Its one
/// precondition is that the prompt's byte length fit in a `u32`; under that
/// precondition it is total, returning a `BlockIndex` for every input with no
/// panic and no error path.
pub fn segment(prompt: &str, seg_version: u32) -> BlockIndex {
    let lines = split_lines(prompt);
    if lines.is_empty() {
        return BlockIndex {
            seg_version,
            atoms: Vec::new(),
            sub_spans: Vec::new(),
        };
    }

    let closing_fence = frontmatter_close(prompt, &lines);
    let mut starts: Vec<usize> = Vec::new();
    let body_start = match closing_fence {
        Some(close) => {
            starts.push(0);
            for (line, span) in lines.iter().enumerate().take(close).skip(1) {
                if is_top_field(line_content(prompt, *span)) {
                    starts.push(line);
                }
            }
            starts.push(close);
            close + 1
        }
        None => 0,
    };

    let mut inside_fence = false;
    let mut previous = Previous::Plain;
    for (line, span) in lines.iter().enumerate().skip(body_start) {
        let content = line_content(prompt, *span);
        if line == body_start {
            starts.push(line);
            if is_fence(content) {
                inside_fence = true;
            } else {
                previous = classify(content);
            }
            continue;
        }
        if inside_fence {
            if is_fence(content) {
                inside_fence = false;
                previous = Previous::ClosedFence;
            }
            continue;
        }
        let opens_atom = is_fence(content)
            || is_heading(content)
            || is_list_item(content)
            || (!is_blank(content)
                && matches!(
                    previous,
                    Previous::Blank | Previous::Heading | Previous::ClosedFence
                ));
        if opens_atom {
            starts.push(line);
        }
        if is_fence(content) {
            inside_fence = true;
        } else {
            previous = classify(content);
        }
    }

    let mut atoms = Vec::with_capacity(starts.len());
    let mut sub_spans = Vec::new();
    for (position, first_line) in starts.iter().copied().enumerate() {
        let last_line = starts
            .get(position + 1)
            .map(|next| next - 1)
            .unwrap_or(lines.len() - 1);
        let byte_start = lines[first_line].0;
        let byte_end = lines[last_line].1;
        let atom_index = position as u32;
        atoms.push(AtomRecord {
            atom_index,
            content_hash: hash::content_hash(&prompt[byte_start..byte_end]),
            byte_start: byte_start as u32,
            byte_end: byte_end as u32,
            line_start: (first_line + 1) as u32,
            line_end: (last_line + 1) as u32,
        });

        let text = &prompt[byte_start..byte_end];
        if !is_prose_atom(prompt, &lines, first_line, body_start, text) {
            continue;
        }
        for (sub_index, (relative_start, relative_end)) in
            split_sentences(text).into_iter().enumerate()
        {
            let start = byte_start + relative_start;
            let end = byte_start + relative_end;
            sub_spans.push(SubSpanRecord {
                parent_atom_index: atom_index,
                sub_index: sub_index as u32,
                content_hash: hash::content_hash(&prompt[start..end]),
                byte_start: start as u32,
                byte_end: end as u32,
                line_start: (line_of(&lines, start) + 1) as u32,
                line_end: (line_of(&lines, end - 1) + 1) as u32,
            });
        }
    }

    BlockIndex {
        seg_version,
        atoms,
        sub_spans,
    }
}

/// Reconstruct the prompt bytes by concatenating each atom's slice in
/// `atomIndex` order.
pub fn reconstruct(index: &BlockIndex, prompt: &str) -> String {
    let mut out = String::with_capacity(prompt.len());
    for atom in &index.atoms {
        out.push_str(&prompt[atom.byte_start as usize..atom.byte_end as usize]);
    }
    out
}

#[derive(Clone, Copy)]
enum Previous {
    Blank,
    Heading,
    ListItem,
    ClosedFence,
    Plain,
}

fn classify(content: &str) -> Previous {
    if is_blank(content) {
        Previous::Blank
    } else if is_heading(content) {
        Previous::Heading
    } else if is_list_item(content) {
        Previous::ListItem
    } else {
        Previous::Plain
    }
}

fn is_well_formed_hash(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn split_lines(prompt: &str) -> Vec<(usize, usize)> {
    let bytes = prompt.as_bytes();
    let mut lines = Vec::new();
    let mut start = 0usize;
    for (offset, byte) in bytes.iter().enumerate() {
        if *byte == b'\n' {
            lines.push((start, offset + 1));
            start = offset + 1;
        }
    }
    if start < bytes.len() {
        lines.push((start, bytes.len()));
    }
    lines
}

fn line_content(prompt: &str, line: (usize, usize)) -> &str {
    let text = &prompt[line.0..line.1];
    text.strip_suffix('\n').unwrap_or(text)
}

fn line_of(lines: &[(usize, usize)], offset: usize) -> usize {
    match lines.binary_search_by(|line| {
        if offset < line.0 {
            std::cmp::Ordering::Greater
        } else if offset >= line.1 {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Equal
        }
    }) {
        Ok(index) => index,
        Err(_) => lines.len().saturating_sub(1),
    }
}

fn frontmatter_close(prompt: &str, lines: &[(usize, usize)]) -> Option<usize> {
    if line_content(prompt, lines[0]) != "---" {
        return None;
    }
    (1..lines.len()).find(|line| line_content(prompt, lines[*line]) == "---")
}

fn strip_indent(content: &str) -> &str {
    content.trim_start_matches([' ', '\t'])
}

fn is_blank(content: &str) -> bool {
    content.bytes().all(|byte| byte == b' ' || byte == b'\t')
}

fn is_fence(content: &str) -> bool {
    strip_indent(content).as_bytes().starts_with(b"```")
}

fn is_heading(content: &str) -> bool {
    content.as_bytes().first() == Some(&b'#')
}

fn is_list_item(content: &str) -> bool {
    let bytes = strip_indent(content).as_bytes();
    if bytes.len() >= 2 && matches!(bytes[0], b'-' | b'*' | b'+') && bytes[1] == b' ' {
        return true;
    }
    let digits = bytes.iter().take_while(|byte| byte.is_ascii_digit()).count();
    digits > 0
        && bytes.len() >= digits + 2
        && matches!(bytes[digits], b'.' | b')')
        && bytes[digits + 1] == b' '
}

fn is_top_field(content: &str) -> bool {
    let bytes = content.as_bytes();
    let first = match bytes.first() {
        Some(byte) => *byte,
        None => return false,
    };
    if !(first.is_ascii_alphanumeric() || first == b'_') {
        return false;
    }
    let run = bytes
        .iter()
        .take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'_' || **byte == b'-')
        .count();
    bytes.get(run) == Some(&b':')
}

fn is_prose_atom(
    prompt: &str,
    lines: &[(usize, usize)],
    first_line: usize,
    body_start: usize,
    text: &str,
) -> bool {
    if first_line < body_start {
        return false;
    }
    let content = line_content(prompt, lines[first_line]);
    if is_heading(content) || is_fence(content) {
        return false;
    }
    text.bytes().any(|byte| !byte.is_ascii_whitespace())
}

fn split_sentences(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut start = 0usize;
    let mut inside_backticks = false;
    let mut offset = 0usize;
    while offset < bytes.len() {
        let byte = bytes[offset];
        if byte == b'`' {
            inside_backticks = !inside_backticks;
            offset += 1;
            continue;
        }
        if inside_backticks {
            offset += 1;
            continue;
        }
        if byte == b'.' || byte == b'!' || byte == b'?' {
            if byte == b'.' && is_protected_dot(bytes, offset) {
                offset += 1;
                continue;
            }
            let mut ahead = offset + 1;
            while ahead < bytes.len() && matches!(bytes[ahead], b' ' | b'\t' | b'\n' | b'\r') {
                ahead += 1;
            }
            let skipped = ahead - (offset + 1);
            if skipped > 0
                && ahead < bytes.len()
                && (bytes[ahead].is_ascii_uppercase() || bytes[ahead].is_ascii_digit())
            {
                spans.push((start, ahead));
                start = ahead;
                offset = ahead;
                continue;
            }
        }
        offset += 1;
    }
    spans.push((start, bytes.len()));
    spans
}

fn is_protected_dot(bytes: &[u8], offset: usize) -> bool {
    if offset >= 1
        && offset + 1 < bytes.len()
        && bytes[offset - 1].is_ascii_alphanumeric()
        && bytes[offset + 1].is_ascii_alphanumeric()
    {
        return true;
    }
    if offset >= 3
        && bytes[offset - 1].is_ascii_alphabetic()
        && bytes[offset - 2] == b'.'
        && bytes[offset - 3].is_ascii_alphabetic()
    {
        return true;
    }
    let mut word_start = offset;
    while word_start > 0 && bytes[word_start - 1].is_ascii_alphabetic() {
        word_start -= 1;
    }
    if word_start == offset {
        return false;
    }
    let word = std::str::from_utf8(&bytes[word_start..offset]).unwrap_or("");
    ABBREVIATIONS.contains(&word)
}
