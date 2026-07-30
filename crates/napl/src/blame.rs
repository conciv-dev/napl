//! Derived line ancestry: blame by canonical replay.
//!
//! Blame is not stored. It is replayed from the accepted patches in causal
//! order: a line that survives a transition unchanged keeps the ancestry it
//! already had, and a line the transition wrote is attributed to that
//! transition. A whole-file rewrite therefore blames the rewriting transition
//! for every line, which is honestly coarse rather than falsely precise.

use serde_json::{json, Value};

use crate::textdiff::{diff_lines, lines, Edit};

/// One revision of a file, as one accepted transition left it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revision {
    /// The transition that produced this content.
    pub transition: String,
    /// The file's full content after that transition.
    pub content: String,
}

/// One line of the final content, with the transition that wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlameLine {
    /// 1-based line number in the final content.
    pub line: usize,
    pub transition: String,
    pub text: String,
}

/// Replay a path's revisions into per-line ancestry.
pub fn blame(revisions: &[Revision]) -> Vec<BlameLine> {
    let mut current: Vec<String> = Vec::new();
    let mut owners: Vec<String> = Vec::new();
    for revision in revisions {
        let next = lines(&revision.content);
        let mut next_owners: Vec<String> = Vec::with_capacity(next.len());
        for edit in diff_lines(&current, &next) {
            match edit {
                // A surviving line keeps the ancestry it already had.
                Edit::Keep(old_index, _) => next_owners.push(owners[old_index].clone()),
                // A written line belongs to the transition that wrote it.
                Edit::Insert(_) => next_owners.push(revision.transition.clone()),
                Edit::Delete(_) => {}
            }
        }
        current = next;
        owners = next_owners;
    }
    current
        .into_iter()
        .zip(owners)
        .enumerate()
        .map(|(index, (text, transition))| BlameLine {
            line: index + 1,
            transition,
            text,
        })
        .collect()
}

/// The canonical JSON body of a blame report.
pub fn blame_json(path: &str, lines: &[BlameLine]) -> Value {
    let entries: Vec<Value> = lines
        .iter()
        .map(|line| {
            json!({
                "line": line.line as u64,
                "text": line.text,
                "transition": line.transition,
            })
        })
        .collect();
    json!({
        "contractVersion": crate::version::CONTRACT_VERSION,
        "lines": entries,
        "path": path,
        "tracked": true,
    })
}

/// The answer for a path no committed module owns: an honest success shape that
/// says so, naming the absent baseline, rather than an empty ancestry a reader
/// would take for a file that exists and was never written.
pub fn untracked_json(path: &str, reason: &str) -> Value {
    json!({
        "contractVersion": crate::version::CONTRACT_VERSION,
        "path": path,
        "reason": reason,
        "tracked": false,
    })
}
