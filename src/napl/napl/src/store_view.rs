//! The read seam between the pure compiler and whatever holds the objects.
//!
//! Everything above this trait is a pure function of the bytes it is handed.
//! The binary implements it over `napl-store`'s on-disk object store; a test
//! implements it over a map. Neither implementation may write, so no derivation
//! in this crate can mutate anything by accident.

use std::collections::BTreeMap;

use napl_store::store_hash::{verify_object, ObjectKind};
use napl_store::store_tree::{validate_tree, EntryKind, Tree};
use serde_json::Value;

use crate::canon::is_object_name;
use crate::error::{error, OutcomeCode, Result};

/// A read-only view over content-addressed objects plus the head pointer.
pub trait ObjectSource {
    /// The full envelope bytes of an object, or `None` when it is absent.
    fn envelope(&self, name: &str) -> Result<Option<Vec<u8>>>;

    /// The current head snapshot name, or `None` for an empty store.
    fn head(&self) -> Result<Option<String>>;

    /// Every object name the store holds, sorted; used by `gc` and `fsck`.
    fn names(&self) -> Result<Vec<String>>;
}

/// True when the object is present and its bytes verify.
pub fn has_object(source: &dyn ObjectSource, name: &str) -> bool {
    is_object_name(name) && matches!(source.envelope(name), Ok(Some(_)))
}

/// Read an object's verified kind and payload.
pub fn get_object(source: &dyn ObjectSource, name: &str) -> Result<(ObjectKind, Vec<u8>)> {
    if !is_object_name(name) {
        return Err(error(
            OutcomeCode::StoreIntegrity,
            format!("{name:?} is not an object name"),
        ));
    }
    let bytes = source.envelope(name)?.ok_or_else(|| {
        error(
            OutcomeCode::StoreIntegrity,
            format!("object {name} is missing"),
        )
    })?;
    let verified = verify_object(name, &bytes).map_err(|e| {
        error(
            OutcomeCode::StoreIntegrity,
            format!("object {name} failed verification: {e}"),
        )
    })?;
    Ok((verified.kind, verified.payload))
}

/// Read an object of an expected kind and parse its payload as JSON.
pub fn get_json(source: &dyn ObjectSource, name: &str, expected: ObjectKind) -> Result<Value> {
    let (kind, payload) = get_object(source, name)?;
    if kind != expected {
        return Err(error(
            OutcomeCode::StoreIntegrity,
            format!(
                "object {name} is a {} but a {} was expected",
                kind.as_wire(),
                expected.as_wire()
            ),
        ));
    }
    serde_json::from_slice(&payload).map_err(|e| {
        error(
            OutcomeCode::StoreIntegrity,
            format!("object {name} is not JSON: {e}"),
        )
    })
}

/// Read one tree object.
pub fn get_tree(source: &dyn ObjectSource, name: &str) -> Result<Tree> {
    let value = get_json(source, name, ObjectKind::Tree)?;
    validate_tree(value).map_err(|e| {
        error(
            OutcomeCode::StoreIntegrity,
            format!("tree {name} is malformed: {e}"),
        )
    })
}

/// Load a tree and every subtree it reaches, keyed by object name, in the shape
/// `napl-store`'s differ expects.
pub fn load_tree_objects(
    source: &dyn ObjectSource,
    root: &str,
    out: &mut BTreeMap<String, Tree>,
) -> Result<()> {
    if out.contains_key(root) {
        return Ok(());
    }
    let tree = get_tree(source, root)?;
    out.insert(root.to_string(), tree.clone());
    for entry in &tree.entries {
        if entry.kind == EntryKind::Dir {
            load_tree_objects(source, &entry.hash, out)?;
        }
    }
    Ok(())
}

/// Flatten a tree into `path -> (blob, mode)`.
pub fn flatten_tree(
    source: &dyn ObjectSource,
    root: &str,
) -> Result<BTreeMap<String, (String, u32)>> {
    let mut out = BTreeMap::new();
    flatten_into(source, root, "", &mut out)?;
    Ok(out)
}

fn flatten_into(
    source: &dyn ObjectSource,
    name: &str,
    prefix: &str,
    out: &mut BTreeMap<String, (String, u32)>,
) -> Result<()> {
    let tree = get_tree(source, name)?;
    for entry in &tree.entries {
        let path = if prefix.is_empty() {
            entry.name.clone()
        } else {
            format!("{prefix}/{}", entry.name)
        };
        match entry.kind {
            EntryKind::File => {
                out.insert(path, (entry.hash.clone(), entry.mode));
            }
            EntryKind::Dir => flatten_into(source, &entry.hash, &path, out)?,
        }
    }
    Ok(())
}

/// Read a blob's payload bytes.
pub fn get_blob(source: &dyn ObjectSource, name: &str) -> Result<Vec<u8>> {
    let (kind, payload) = get_object(source, name)?;
    if kind != ObjectKind::Blob {
        return Err(error(
            OutcomeCode::StoreIntegrity,
            format!("object {name} is a {} but a blob was expected", kind.as_wire()),
        ));
    }
    Ok(payload)
}
