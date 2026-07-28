//! Attribution: the mapping from prompt body line ranges to generated line
//! ranges, the one owned fact whose write path is the commit.
//!
//! An attribution update rides a commit for its module. Commit validates every
//! claim it makes against content it can recompute: the file paths against the
//! module's owned globs and the ingested candidate, the code line ranges against
//! the candidate bytes, the prompt line ranges against the current normalized
//! body. A claim that cannot be proven is rejected, never guessed past. The
//! record is content addressed and materialized as a view the language server
//! reads; freshness is a separate fact the module state carries.

use std::collections::BTreeMap;

use napl_store::store_hash::{object_name, ObjectKind};

use crate::error::{error, OutcomeCode, Result};
use crate::paths::is_under;
use crate::target::{is_owned_path, TargetDef};

/// One attributed span: a prompt body line range, the generated file, its line
/// range, and a human note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub prompt_start: u32,
    pub prompt_end: u32,
    pub file: String,
    pub line_start: u32,
    pub line_end: u32,
    pub note: String,
}

/// A parsed attribution record for one module and target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribution {
    pub module: String,
    pub target: String,
    /// True when the record was installed through the `--no-verify` escape hatch
    /// and therefore was never proven against the content it points at.
    pub stale: bool,
    pub entries: Vec<Entry>,
}

/// Parse an attribution record from its YAML view.
///
/// A record the parser cannot make sense of yields `None` rather than an error,
/// so a reader degrades to empty instead of blocking on a malformed byte.
pub fn parse(text: &str) -> Option<Attribution> {
    let unified = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut module: Option<String> = None;
    let mut target: Option<String> = None;
    let mut stale = false;
    let mut entries: Vec<Entry> = Vec::new();
    let mut in_entries = false;
    let mut entry_indent: Option<usize> = None;
    let mut current: Vec<(String, Vec<String>)> = Vec::new();
    let mut pending_key: Option<String> = None;

    let flush = |current: &mut Vec<(String, Vec<String>)>, entries: &mut Vec<Entry>| {
        if let Some(entry) = build_entry(current) {
            entries.push(entry);
        }
        current.clear();
    };

    for raw in unified.split('\n') {
        if raw.trim().is_empty() {
            continue;
        }
        let indent = raw.len() - raw.trim_start().len();
        if indent == 0 {
            if in_entries {
                flush(&mut current, &mut entries);
                in_entries = false;
            }
            let (key, value) = raw.split_once(':')?;
            match key.trim() {
                "module" => module = Some(unquote(value.trim())),
                "target" => target = Some(unquote(value.trim())),
                "stale" => stale = value.trim() == "true",
                "entries" => {
                    in_entries = true;
                    entry_indent = None;
                }
                _ => {}
            }
            pending_key = None;
            continue;
        }
        if !in_entries {
            continue;
        }
        let trimmed = raw.trim_start();
        let is_item = trimmed == "-" || trimmed.starts_with("- ");
        let starts_entry = is_item && entry_indent.map(|width| indent <= width).unwrap_or(true);
        if starts_entry {
            flush(&mut current, &mut entries);
            entry_indent = Some(indent);
            pending_key = None;
            let rest = trimmed.strip_prefix("- ").unwrap_or("").trim();
            if !rest.is_empty() {
                append_field(&mut current, &mut pending_key, rest);
            }
            continue;
        }
        if is_item {
            let value = trimmed.strip_prefix("- ").unwrap_or("").trim();
            if let Some(key) = &pending_key {
                if let Some(slot) = current.iter_mut().find(|(field, _)| field == key) {
                    slot.1.push(unquote(value));
                }
            }
            continue;
        }
        append_field(&mut current, &mut pending_key, trimmed);
    }
    if in_entries {
        flush(&mut current, &mut entries);
    }

    Some(Attribution {
        module: module?,
        target: target.unwrap_or_default(),
        stale,
        entries,
    })
}

fn append_field(
    current: &mut Vec<(String, Vec<String>)>,
    pending_key: &mut Option<String>,
    text: &str,
) {
    let Some((key, value)) = text.split_once(':') else {
        return;
    };
    let key = key.trim().to_string();
    let value = value.trim();
    if value.is_empty() {
        current.push((key.clone(), Vec::new()));
        *pending_key = Some(key);
    } else {
        current.push((key, vec![unquote(value)]));
        *pending_key = None;
    }
}

fn build_entry(fields: &[(String, Vec<String>)]) -> Option<Entry> {
    let mut prompt: Option<(u32, u32)> = None;
    let mut lines: Option<(u32, u32)> = None;
    let mut file: Option<String> = None;
    let mut note = String::new();
    for (key, values) in fields {
        match key.as_str() {
            "promptLines" => prompt = pair(values),
            "lines" => lines = pair(values),
            "file" => file = values.first().cloned(),
            "note" => note = values.first().cloned().unwrap_or_default(),
            _ => {}
        }
    }
    let (prompt_start, prompt_end) = prompt?;
    let (line_start, line_end) = lines?;
    Some(Entry {
        prompt_start,
        prompt_end,
        file: file?,
        line_start,
        line_end,
        note,
    })
}

fn pair(values: &[String]) -> Option<(u32, u32)> {
    let first = values.first()?.parse::<u32>().ok()?;
    let second = values.get(1)?.parse::<u32>().ok()?;
    Some((first.min(second), first.max(second)))
}

fn unquote(text: &str) -> String {
    let quoted = text.len() >= 2
        && ((text.starts_with('"') && text.ends_with('"'))
            || (text.starts_with('\'') && text.ends_with('\'')));
    if quoted {
        text[1..text.len() - 1].to_string()
    } else {
        text.to_string()
    }
}

/// A note reduced to the small character set the view grammar round trips: a
/// double quote or a newline in a note would break the flat YAML the parser
/// reads back, so both collapse deterministically.
fn sanitize_note(note: &str) -> String {
    note.replace(['\n', '\r'], " ").replace('"', "'")
}

/// Serialize an attribution to its canonical YAML view.
///
/// This is a pure function of the record: the same attribution serializes to the
/// same bytes, which is what lets the view double as the content-addressed
/// record. Entries are emitted in the order they arrive, so a producer controls
/// the record's shape and the compiler only proves it.
pub fn to_yaml(attribution: &Attribution) -> Vec<u8> {
    let mut out = String::new();
    out.push_str(&format!("module: {}\n", attribution.module));
    out.push_str(&format!("target: {}\n", attribution.target));
    out.push_str(&format!("stale: {}\n", attribution.stale));
    out.push_str("entries:\n");
    for entry in &attribution.entries {
        out.push_str("  - promptLines:\n");
        out.push_str(&format!("      - {}\n", entry.prompt_start));
        out.push_str(&format!("      - {}\n", entry.prompt_end));
        out.push_str(&format!("    file: {}\n", entry.file));
        out.push_str("    lines:\n");
        out.push_str(&format!("      - {}\n", entry.line_start));
        out.push_str(&format!("      - {}\n", entry.line_end));
        out.push_str(&format!("    note: \"{}\"\n", sanitize_note(&entry.note)));
    }
    out.into_bytes()
}

/// The content identity of an attribution record: the blob name of its canonical
/// view. The view the language server reads is these same bytes.
pub fn record_hash(attribution: &Attribution) -> String {
    object_name(ObjectKind::Blob, &to_yaml(attribution))
}

/// The workspace-relative path an attribution view materializes at.
pub fn view_path(module: &str) -> String {
    format!(".napl/attribution/{module}.yaml")
}

/// Re-root every entry's file prefix from `old_root` to `dest`, leaving line
/// content untouched. This is the only recomputation a relocation performs on an
/// attribution: the mapping's lines are the same lines, at a new placement.
pub fn remap_prefix(attribution: &mut Attribution, old_root: &str, dest: &str) {
    let prefix = format!("{old_root}/");
    for entry in &mut attribution.entries {
        if let Some(rest) = entry.file.strip_prefix(&prefix) {
            entry.file = format!("{dest}/{rest}");
        }
    }
}

/// The number of lines a body of text addresses.
fn line_count(text: &str) -> u32 {
    text.lines().count() as u32
}

/// Validate every claim an attribution update makes, before anything installs.
///
/// A claim the compiler cannot prove from content is `invalid-candidate`, named
/// exactly: a file outside the module's owned outputs or absent from the
/// candidate, a code line range past the end of its file, a prompt line range
/// past the end of the normalized body. An update that maps nothing is rejected
/// too, so an empty update can never stand in for a real one.
pub fn validate(
    target: &TargetDef,
    root: &str,
    module: &str,
    candidate_files: &BTreeMap<String, Vec<u8>>,
    prompt_body_lines: u32,
    attribution: &Attribution,
) -> Result<()> {
    let bad = |why: String| error(OutcomeCode::InvalidCandidate, why);
    if attribution.module != module {
        return Err(bad(format!(
            "attribution names module {:?} but the commit is for {module:?}",
            attribution.module
        )));
    }
    if attribution.target != target.name {
        return Err(bad(format!(
            "attribution names target {:?} but the commit is for {:?}",
            attribution.target, target.name
        )));
    }
    if attribution.entries.is_empty() {
        return Err(bad(format!(
            "attribution update for module {module:?} maps nothing"
        )));
    }
    for entry in &attribution.entries {
        if entry.prompt_start == 0 || entry.prompt_start > entry.prompt_end {
            return Err(bad(format!(
                "attribution entry for {:?} has an empty prompt range {}-{}",
                entry.file, entry.prompt_start, entry.prompt_end
            )));
        }
        if entry.prompt_end > prompt_body_lines {
            return Err(bad(format!(
                "attribution entry for {:?} names prompt lines {}-{} but the body has {} lines",
                entry.file, entry.prompt_start, entry.prompt_end, prompt_body_lines
            )));
        }
        if entry.line_start == 0 || entry.line_start > entry.line_end {
            return Err(bad(format!(
                "attribution entry for {:?} has an empty code range {}-{}",
                entry.file, entry.line_start, entry.line_end
            )));
        }
        if !is_under(&entry.file, root) || !is_owned_path(target, root, &entry.file) {
            return Err(bad(format!(
                "attribution entry names {:?}, which is not an owned output of the crate {root:?}",
                entry.file
            )));
        }
        let Some(bytes) = candidate_files.get(&entry.file) else {
            return Err(bad(format!(
                "attribution entry names {:?}, which the candidate does not contain",
                entry.file
            )));
        };
        let lines = line_count(&String::from_utf8_lossy(bytes));
        if entry.line_end > lines {
            return Err(bad(format!(
                "attribution entry names {:?} lines {}-{} but the file has {} lines",
                entry.file, entry.line_start, entry.line_end, lines
            )));
        }
    }
    Ok(())
}
