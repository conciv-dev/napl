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
///
/// The empty prefix is the workspace root itself, exactly as a prompt at the
/// workspace root means the workspace root is the crate directory. Every
/// workspace-relative path is inside it, so containment against the empty root
/// is total rather than vacuously false.
pub fn is_under(path: &str, prefix: &str) -> bool {
    if prefix.is_empty() {
        return true;
    }
    path == prefix || path.starts_with(&format!("{prefix}/"))
}

/// Join a placement root with a workspace-relative remainder.
///
/// The empty root is the workspace root, so the join is the remainder itself:
/// it never fabricates a leading separator that nothing could match.
pub fn join_root(root: &str, rest: &str) -> String {
    if root.is_empty() {
        return rest.to_string();
    }
    if rest.is_empty() {
        return root.to_string();
    }
    format!("{root}/{rest}")
}

/// True for the bytes an encoded segment may carry unchanged.
fn is_segment_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'_' || byte == b'-'
}

/// Encode an unrestricted name as one path segment, injectively and reversibly.
///
/// A module name is any non-empty single-line scalar, so it is never used raw
/// where a record path or a store key needs a segment. Every byte outside
/// `[A-Za-z0-9._-]` becomes `%XX` with uppercase hex, and a name that is exactly
/// `.` or `..` has its dots encoded as well. An encoded segment is therefore
/// never `/`, `\`, empty, `.`, or `..`, and can neither traverse nor alias a
/// directory. A name already drawn from the safe subset, and not `.` or `..`,
/// encodes to itself, so `todo-app` stays `todo-app` on disk.
pub fn encode_name(name: &str) -> String {
    if name == "." || name == ".." {
        return name.chars().map(|_| "%2E").collect();
    }
    let mut out = String::with_capacity(name.len());
    for byte in name.as_bytes() {
        if is_segment_byte(*byte) {
            out.push(char::from(*byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Recover the exact name an encoded segment was produced from.
///
/// `None` is a segment this encoding could not have produced: a truncated or
/// non-hex escape, or bytes that are not valid UTF-8 once decoded.
pub fn decode_name(segment: &str) -> Option<String> {
    let bytes = segment.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let hex = segment.get(index + 1..index + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}
