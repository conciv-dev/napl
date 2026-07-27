//! Canonical JSON: sorted keys, no insignificant whitespace, minimal number
//! encoding, exactly one trailing newline.
//!
//! Canonical bytes are the only serialization that ever reaches a hash or a
//! stdout artifact, so the encoder is written by hand rather than delegated to
//! a formatter whose output could drift between releases.

use serde_json::Value;

use crate::error::{error, OutcomeCode, Result};

/// Serialize a value to its canonical byte form, including the trailing newline.
pub fn canonical_bytes(value: &Value) -> Result<Vec<u8>> {
    let mut out = String::new();
    write_value(value, &mut out)?;
    out.push('\n');
    Ok(out.into_bytes())
}

/// Serialize a value to its canonical string form, without the trailing newline.
pub fn canonical_string(value: &Value) -> Result<String> {
    let mut out = String::new();
    write_value(value, &mut out)?;
    Ok(out)
}

/// Parse canonical (or merely valid) JSON bytes.
pub fn parse_json(bytes: &[u8], context: &str) -> Result<Value> {
    serde_json::from_slice(bytes)
        .map_err(|e| error(OutcomeCode::InvalidReceipt, format!("{context}: invalid JSON: {e}")))
}

fn write_value(value: &Value, out: &mut String) -> Result<()> {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => {
            if let Some(u) = n.as_u64() {
                out.push_str(&u.to_string());
            } else if let Some(i) = n.as_i64() {
                out.push_str(&i.to_string());
            } else {
                return Err(error(
                    OutcomeCode::StoreIntegrity,
                    "canonical JSON forbids non-integer numbers",
                ));
            }
        }
        Value::String(s) => write_string(s, out),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(item, out)?;
            }
            out.push(']');
        }
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
            out.push('{');
            for (i, key) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_string(key, out);
                out.push(':');
                write_value(&map[key.as_str()], out)?;
            }
            out.push('}');
        }
    }
    Ok(())
}

fn write_string(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}
