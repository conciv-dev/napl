//! The portable path grammar and its collision-detecting normalization.
//!
//! Every path the compiler records is workspace-relative, `/`-separated, and
//! drawn from a portable segment grammar. Two distinct spellings that normalize
//! to the same key are rejected rather than silently merged, so a workspace can
//! never mean different things on a case-sensitive and a case-folding
//! filesystem.

use std::collections::BTreeMap;
use std::path::Path;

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
    let reject = |why: &str| -> CompilerError {
        error(code, format!("path {path:?} rejected: {why}"))
    };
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
        let mut chars = segment.chars();
        let first = chars.next().expect("segment is non-empty");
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

/// Reject a path set whose members collide after normalization.
///
/// Returns the paths sorted, so callers never depend on discovery order.
pub fn dedupe_paths(paths: &[String], code: OutcomeCode) -> Result<Vec<String>> {
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    for path in paths {
        check_canonical_path(path, code)?;
        let key = normalize_path_key(path);
        if let Some(prior) = seen.insert(key.clone(), path.as_str()) {
            return Err(error(
                code,
                format!("paths {prior:?} and {path:?} collide after normalization as {key:?}"),
            ));
        }
    }
    let mut sorted: Vec<String> = paths.to_vec();
    sorted.sort();
    Ok(sorted)
}

/// Express `path` relative to `root` in the canonical grammar.
pub fn relative_canonical(root: &Path, path: &Path, code: OutcomeCode) -> Result<String> {
    let rest = path.strip_prefix(root).map_err(|_| {
        error(
            code,
            format!("{} escapes the root {}", path.display(), root.display()),
        )
    })?;
    let mut parts: Vec<String> = Vec::new();
    for component in rest.components() {
        match component {
            std::path::Component::Normal(os) => {
                let s = os.to_str().ok_or_else(|| {
                    error(code, format!("{} is not valid UTF-8", path.display()))
                })?;
                parts.push(s.to_string());
            }
            _ => {
                return Err(error(
                    code,
                    format!("{} contains a non-portable component", path.display()),
                ))
            }
        }
    }
    let joined = parts.join("/");
    check_canonical_path(&joined, code)?;
    Ok(joined)
}

/// True when `path` is inside the directory `prefix` (or is it).
pub fn is_under(path: &str, prefix: &str) -> bool {
    path == prefix || path.starts_with(&format!("{prefix}/"))
}
