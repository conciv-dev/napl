//! The portable path grammar and its collision-detecting normalization.
//!
//! Every path the compiler records is workspace-relative, `/`-separated, and
//! drawn from a portable segment grammar. Two spellings that normalize to the
//! same key are rejected rather than silently merged, so a workspace can never
//! mean different things on a case-sensitive and a case-folding filesystem.

use crate::error::{error, CompilerError, OutcomeCode, Result};

/// Longest permitted single path segment.
pub const MAX_SEGMENT_LEN: usize = 128;

/// Longest permitted canonical path.
pub const MAX_PATH_LEN: usize = 1024;

/// Validate a workspace-relative path against the portable grammar.
///
/// Rejects absolute paths, backslashes, empty / `.` / `..` segments, segments
/// outside `[A-Za-z0-9._-]`, segments that do not start alphanumeric, and
/// anything over the length bounds.
pub fn check_canonical_path(path: &str, code: OutcomeCode) -> Result<()> {
    let reject = |why: &str| -> CompilerError { error(code, format!("path {path:?} rejected: {why}")) };
    if path.is_empty() {
        return Err(reject("empty"));
    }
    if path.len() > MAX_PATH_LEN {
        return Err(reject("exceeds maximum path length"));
    }
    if path.starts_with('/') {
        return Err(reject("absolute"));
    }
    if path.contains('\\') {
        return Err(reject("contains a backslash"));
    }
    if path.contains('\0') {
        return Err(reject("contains a NUL byte"));
    }
    for segment in path.split('/') {
        if segment.is_empty() {
            return Err(reject("contains an empty segment"));
        }
        if segment == "." || segment == ".." {
            return Err(reject("contains a relative segment"));
        }
        if segment.len() > MAX_SEGMENT_LEN {
            return Err(reject("segment exceeds maximum length"));
        }
        let first = segment.chars().next().expect("segment is non-empty");
        if !first.is_ascii_alphanumeric() {
            return Err(reject("segment does not start with an ASCII alphanumeric"));
        }
        for c in segment.chars() {
            if !(c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-') {
                return Err(reject("segment uses a character outside the portable grammar"));
            }
        }
    }
    Ok(())
}

/// The collision key for a canonical path: ASCII case folded.
pub fn normalize_path_key(path: &str) -> String {
    path.to_ascii_lowercase()
}

/// True when `path` is inside the directory `prefix`, or is it.
pub fn is_under(path: &str, prefix: &str) -> bool {
    path == prefix || path.starts_with(&format!("{prefix}/"))
}
