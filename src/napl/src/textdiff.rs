//! Line-oriented diffing and the canonical patch rendering `napl diff` emits.
//!
//! The patch format is fixed here rather than borrowed from a formatter, so the
//! bytes are stable across releases: hunk headers are `@@ -a,b +c,d @@`, context
//! is three lines, and a file with no changes contributes nothing at all.

use std::collections::BTreeMap;

/// One line-level edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    Keep(usize, usize),
    Delete(usize),
    Insert(usize),
}

/// Split content into lines, dropping one trailing newline.
pub fn lines(text: &str) -> Vec<String> {
    let trimmed = text.strip_suffix('\n').unwrap_or(text);
    if trimmed.is_empty() && text.is_empty() {
        return Vec::new();
    }
    trimmed.split('\n').map(str::to_string).collect()
}

/// The longest-common-subsequence edit script between two line sequences.
///
/// The script is the canonical one: among equal-length scripts the table walk
/// always prefers a deletion before an insertion, so the same input pair always
/// renders the same patch.
pub fn diff_lines(old: &[String], new: &[String]) -> Vec<Edit> {
    let (rows, cols) = (old.len(), new.len());
    let mut table = vec![0usize; (rows + 1) * (cols + 1)];
    let at = |r: usize, c: usize| r * (cols + 1) + c;
    for r in (0..rows).rev() {
        for c in (0..cols).rev() {
            table[at(r, c)] = if old[r] == new[c] {
                table[at(r + 1, c + 1)] + 1
            } else {
                table[at(r + 1, c)].max(table[at(r, c + 1)])
            };
        }
    }

    let mut edits: Vec<Edit> = Vec::new();
    let (mut r, mut c) = (0usize, 0usize);
    while r < rows && c < cols {
        if old[r] == new[c] {
            edits.push(Edit::Keep(r, c));
            r += 1;
            c += 1;
        } else if table[at(r + 1, c)] >= table[at(r, c + 1)] {
            edits.push(Edit::Delete(r));
            r += 1;
        } else {
            edits.push(Edit::Insert(c));
            c += 1;
        }
    }
    while r < rows {
        edits.push(Edit::Delete(r));
        r += 1;
    }
    while c < cols {
        edits.push(Edit::Insert(c));
        c += 1;
    }
    edits
}

/// Render a unified patch for one path. Empty when the contents match.
pub fn render_patch(path: &str, old: &str, new: &str) -> String {
    let old_lines = lines(old);
    let new_lines = lines(new);
    if old_lines == new_lines {
        return String::new();
    }
    let edits = diff_lines(&old_lines, &new_lines);
    let context = 3usize;
    let interesting: Vec<usize> = edits
        .iter()
        .enumerate()
        .filter(|(_, edit)| !matches!(edit, Edit::Keep(_, _)))
        .map(|(index, _)| index)
        .collect();

    let mut hunks: Vec<(usize, usize)> = Vec::new();
    for index in interesting {
        let start = index.saturating_sub(context);
        let end = (index + context + 1).min(edits.len());
        match hunks.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => hunks.push((start, end)),
        }
    }

    let mut out = String::new();
    out.push_str(&format!("--- a/{path}\n+++ b/{path}\n"));
    for (start, end) in hunks {
        let slice = &edits[start..end];
        let old_start = slice
            .iter()
            .find_map(|edit| match edit {
                Edit::Keep(r, _) | Edit::Delete(r) => Some(*r + 1),
                Edit::Insert(_) => None,
            })
            .unwrap_or(0);
        let new_start = slice
            .iter()
            .find_map(|edit| match edit {
                Edit::Keep(_, c) | Edit::Insert(c) => Some(*c + 1),
                Edit::Delete(_) => None,
            })
            .unwrap_or(0);
        let old_count = slice
            .iter()
            .filter(|e| matches!(e, Edit::Keep(_, _) | Edit::Delete(_)))
            .count();
        let new_count = slice
            .iter()
            .filter(|e| matches!(e, Edit::Keep(_, _) | Edit::Insert(_)))
            .count();
        out.push_str(&format!(
            "@@ -{old_start},{old_count} +{new_start},{new_count} @@\n"
        ));
        for edit in slice {
            match edit {
                Edit::Keep(r, _) => out.push_str(&format!(" {}\n", old_lines[*r])),
                Edit::Delete(r) => out.push_str(&format!("-{}\n", old_lines[*r])),
                Edit::Insert(c) => out.push_str(&format!("+{}\n", new_lines[*c])),
            }
        }
    }
    out
}

/// Render a whole workspace drift patch: every changed path, in path order.
pub fn render_drift(
    committed: &BTreeMap<String, String>,
    working: &BTreeMap<String, String>,
) -> String {
    let mut paths: Vec<&String> = committed.keys().chain(working.keys()).collect();
    paths.sort();
    paths.dedup();
    let mut out = String::new();
    for path in paths {
        let old = committed.get(path).map(String::as_str).unwrap_or("");
        let new = working.get(path).map(String::as_str).unwrap_or("");
        out.push_str(&render_patch(path, old, new));
    }
    out
}
