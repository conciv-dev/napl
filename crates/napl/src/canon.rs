//! Canonical bytes and object naming, delegated to the ported store.
//!
//! The byte-level contract belongs to `napl-store`: the envelope
//! `napl-store <kind> v1 <len>\n<payload>`, the SHA-256 name, and canonical JSON
//! with recursively sorted keys and exactly one trailing newline. This module
//! adds nothing to it; it only spells the two shapes the compiler reaches for
//! (canonical bytes of a value, and the name that value takes under a kind) so
//! no caller ever hand-rolls a second encoder.

use napl_store::store_hash::{canonical_json, object_name, ObjectKind};
use serde_json::Value;

use crate::error::{error, OutcomeCode, Result};

/// Canonical bytes of a JSON value, trailing newline included.
pub fn canonical_bytes(value: &Value) -> Vec<u8> {
    canonical_json(value)
}

/// The name a JSON value takes under `kind`, with its canonical payload.
pub fn hash_json(kind: ObjectKind, value: &Value) -> (String, Vec<u8>) {
    let payload = canonical_json(value);
    let name = object_name(kind, &payload);
    (name, payload)
}

/// The name a JSON value takes under `kind`.
pub fn json_hash(kind: ObjectKind, value: &Value) -> String {
    hash_json(kind, value).0
}

/// True when `text` is a well-formed object name: 64 lowercase hex digits.
pub fn is_object_name(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Parse JSON bytes, reporting failure under `code`.
pub fn parse_json(bytes: &[u8], context: &str, code: OutcomeCode) -> Result<Value> {
    serde_json::from_slice(bytes)
        .map_err(|e| error(code, format!("{context}: invalid JSON: {e}")))
}
