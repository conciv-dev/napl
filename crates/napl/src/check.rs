//! `napl check`: dry validation of an on-disk prompt file before `add`.
//!
//! It reuses the reader `add` uses, so passing here means the prompt parses
//! there: frontmatter shape and the module-name rules of the napl contract, body
//! normalization, the `::: test` directive grammar including canonical JSON in
//! `given` and `expect`, and case-name uniqueness across frontmatter and body.
//! Findings are canonical JSON on stdout, each naming the file, the line, and
//! what failed. The store is never opened, nothing stages, and no clock or
//! randomness is read, so the same bytes always produce the same findings.
//!
//! Passing says the prompt parses. It says nothing about outcomes that depend on
//! a candidate, an attribution map, or placement, and its wording never implies
//! otherwise.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::canon::canonical_bytes;
use crate::cli::{positional, resolve_workspace, CliResult};
use crate::error::Result;
use crate::source::parse_source;

/// The findings schema version. Bumped only when the shape changes.
pub const CHECK_VERSION: u32 = 1;

pub(crate) fn run_check(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let given = match positional(args, 1) {
        Ok(path) => path,
        Err(_) => return Ok(usage("napl check needs the path of a prompt file")),
    };
    let path = PathBuf::from(&given);
    let absolute = if path.is_absolute() {
        path
    } else {
        cwd.join(&path)
    };
    let text = match std::fs::read_to_string(&absolute) {
        Ok(text) => text,
        Err(err) => return Ok(usage(&format!("{given}: {err}"))),
    };

    let file = displayed_path(cwd, args, &absolute, &given);
    let findings: Vec<Value> = match parse_source(&file, &text) {
        Ok(_) => Vec::new(),
        Err(err) => vec![finding(&file, &text, &err.detail)],
    };
    let exit_code = if findings.is_empty() { 0 } else { 1 };
    let payload = json!({
        "checkVersion": CHECK_VERSION,
        "contractVersion": crate::version::CONTRACT_VERSION,
        "file": file,
        "findings": findings,
        "valid": findings.is_empty(),
    });
    Ok(CliResult {
        stdout: canonical_bytes(&payload),
        exit_code,
    })
}

/// The path a finding names: workspace-relative where a workspace contains the
/// file, so no absolute path reaches the output, and the path as given
/// otherwise.
fn displayed_path(cwd: &Path, args: &[String], absolute: &Path, given: &str) -> String {
    if let Ok(workspace) = resolve_workspace(cwd, args) {
        if let Ok(relative) = absolute.strip_prefix(&workspace) {
            return relative.to_string_lossy().replace('\\', "/");
        }
    }
    given.to_string()
}

/// One finding: the file, the file line it sits on, and what failed. The reader
/// reports the highest precedence problem it found, so a prompt with several
/// faults names the one that stops `add` first.
fn finding(file: &str, text: &str, detail: &str) -> Value {
    let stripped = detail
        .strip_prefix(&format!("{file}: "))
        .unwrap_or(detail)
        .to_string();
    json!({
        "detail": stripped,
        "file": file,
        "line": locate(text, &stripped),
    })
}

/// The file line a diagnostic names. A directive diagnostic names a
/// body-normalized line, which the frontmatter offset turns back into a file
/// line; a frontmatter diagnostic quotes the offending line, which is searched
/// for verbatim. A diagnostic that names neither points at the file's first
/// line, which is the only honest answer available.
fn locate(text: &str, detail: &str) -> u32 {
    if let Some(body_line) = number_after(detail, "body line ") {
        return body_offset(text) + body_line;
    }
    if let Some(snippet) = first_quoted(detail) {
        if let Some(line) = line_of(text, &snippet) {
            return line;
        }
    }
    1
}

/// The count of file lines the frontmatter occupies, including both fences, so
/// body line 1 sits at `offset + 1`.
fn body_offset(text: &str) -> u32 {
    let unified = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut fences = 0usize;
    for (index, line) in unified.split('\n').enumerate() {
        if line == "---" {
            fences += 1;
            if fences == 2 {
                return (index + 1) as u32;
            }
        }
    }
    0
}

fn number_after(detail: &str, marker: &str) -> Option<u32> {
    let rest = detail.split_once(marker)?.1;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The content of the first double-quoted run in a diagnostic, which is how the
/// reader quotes an offending source line.
fn first_quoted(detail: &str) -> Option<String> {
    let open = detail.find('"')?;
    let rest = &detail[open + 1..];
    let close = rest.find('"')?;
    let inner = &rest[..close];
    if inner.is_empty() {
        return None;
    }
    Some(inner.to_string())
}

fn line_of(text: &str, snippet: &str) -> Option<u32> {
    let unified = text.replace("\r\n", "\n").replace('\r', "\n");
    unified
        .split('\n')
        .position(|line| line.contains(snippet))
        .map(|index| (index + 1) as u32)
}

/// A usage refusal: canonical JSON on stderr and the pinned exit code 2. An
/// unreadable path is usage, not a finding, because there is no prompt to judge.
fn usage(detail: &str) -> CliResult {
    let payload = json!({
        "checkVersion": CHECK_VERSION,
        "contractVersion": crate::version::CONTRACT_VERSION,
        "detail": detail,
        "outcome": "check-usage",
    });
    let bytes = canonical_bytes(&payload);
    let stderr = std::io::stderr();
    let mut lock = stderr.lock();
    let _ = lock.write_all(&bytes);
    let _ = lock.flush();
    CliResult {
        stdout: Vec::new(),
        exit_code: 2,
    }
}
