//! Content addressing: the framed envelope and its SHA-256 name.
//!
//! Every object is framed `dc-store <kind> v1 <len>\n<payload>` and named by the
//! SHA-256 of the whole envelope. The kind token lives inside the hashed bytes,
//! so domain separation between kinds is structural: the same payload under two
//! kinds can never collide.

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::canon::canonical_bytes;
use crate::error::{error, OutcomeCode, Result};

/// The closed set of storable object kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ObjectKind {
    Blob,
    Tree,
    ModuleState,
    Event,
    Snapshot,
    Transition,
    Receipt,
    Surface,
    TargetDef,
}

/// The kind token as it appears inside the hashed envelope.
pub fn kind_token(kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Blob => "blob",
        ObjectKind::Tree => "tree",
        ObjectKind::ModuleState => "module-state",
        ObjectKind::Event => "event",
        ObjectKind::Snapshot => "snapshot",
        ObjectKind::Transition => "transition",
        ObjectKind::Receipt => "receipt",
        ObjectKind::Surface => "surface",
        ObjectKind::TargetDef => "target-def",
    }
}

/// Parse a kind token back into its variant.
pub fn kind_from_token(token: &str) -> Option<ObjectKind> {
    match token {
        "blob" => Some(ObjectKind::Blob),
        "tree" => Some(ObjectKind::Tree),
        "module-state" => Some(ObjectKind::ModuleState),
        "event" => Some(ObjectKind::Event),
        "snapshot" => Some(ObjectKind::Snapshot),
        "transition" => Some(ObjectKind::Transition),
        "receipt" => Some(ObjectKind::Receipt),
        "surface" => Some(ObjectKind::Surface),
        "target-def" => Some(ObjectKind::TargetDef),
        _ => None,
    }
}

/// Frame a payload into its hashable envelope.
pub fn envelope(kind: ObjectKind, payload: &[u8]) -> Vec<u8> {
    let header = format!("dc-store {} v1 {}\n", kind_token(kind), payload.len());
    let mut out = Vec::with_capacity(header.len() + payload.len());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(payload);
    out
}

/// Split an envelope back into its kind and payload, verifying the frame.
pub fn parse_envelope(bytes: &[u8]) -> Result<(ObjectKind, Vec<u8>)> {
    let nl = bytes
        .iter()
        .position(|b| *b == b'\n')
        .ok_or_else(|| error(OutcomeCode::StoreIntegrity, "envelope has no header terminator"))?;
    let header = std::str::from_utf8(&bytes[..nl])
        .map_err(|_| error(OutcomeCode::StoreIntegrity, "envelope header is not UTF-8"))?;
    let parts: Vec<&str> = header.split(' ').collect();
    if parts.len() != 4 || parts[0] != "dc-store" || parts[2] != "v1" {
        return Err(error(
            OutcomeCode::StoreIntegrity,
            format!("malformed envelope header: {header:?}"),
        ));
    }
    let kind = kind_from_token(parts[1])
        .ok_or_else(|| error(OutcomeCode::StoreIntegrity, format!("unknown kind {:?}", parts[1])))?;
    let len: usize = parts[3]
        .parse()
        .map_err(|_| error(OutcomeCode::StoreIntegrity, "envelope length is not a number"))?;
    let payload = &bytes[nl + 1..];
    if payload.len() != len {
        return Err(error(
            OutcomeCode::StoreIntegrity,
            format!("envelope length {len} does not match payload {}", payload.len()),
        ));
    }
    Ok((kind, payload.to_vec()))
}

/// Lowercase hex SHA-256 of the framed envelope: the object's name.
pub fn hash_envelope(kind: ObjectKind, payload: &[u8]) -> String {
    hex(&Sha256::digest(envelope(kind, payload)))
}

/// Canonicalize a JSON value, then hash it under `kind`, returning name and payload.
pub fn hash_json(kind: ObjectKind, value: &Value) -> Result<(String, Vec<u8>)> {
    let payload = canonical_bytes(value)?;
    let name = hash_envelope(kind, &payload);
    Ok((name, payload))
}

/// The name a JSON object would take under `kind`, discarding the payload.
pub fn json_hash(kind: ObjectKind, value: &Value) -> Result<String> {
    Ok(hash_json(kind, value)?.0)
}

/// True when `s` is a well-formed object name: 64 lowercase hex digits.
pub fn is_object_name(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}
