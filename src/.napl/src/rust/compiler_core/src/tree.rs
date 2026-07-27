//! Merkle directory trees over owned output files.
//!
//! A tree names a directory by naming its children, so a module's whole owned
//! output collapses to one hash that can be compared without reading bytes.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::error::{error, OutcomeCode, Result};
use crate::hash::{hash_json, ObjectKind};

/// A tree object ready to be written: its name and its canonical payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeObject {
    pub hash: String,
    pub payload: Vec<u8>,
}

/// Build the whole tree object set for a path-to-blob mapping.
///
/// Returns the root hash and every tree object involved, deduplicated and sorted
/// by hash so the write order never depends on traversal order.
pub fn build_tree(entries: &BTreeMap<String, String>) -> Result<(String, Vec<TreeObject>)> {
    let mut objects: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let paired: Vec<(Vec<String>, String)> = entries
        .iter()
        .map(|(path, blob)| (path.split('/').map(str::to_string).collect(), blob.clone()))
        .collect();
    let root = build_level(&paired, &mut objects)?;
    let list = objects
        .into_iter()
        .map(|(hash, payload)| TreeObject { hash, payload })
        .collect();
    Ok((root, list))
}

/// The identity of the empty tree.
pub fn empty_tree_hash() -> Result<String> {
    Ok(build_tree(&BTreeMap::new())?.0)
}

fn build_level(
    entries: &[(Vec<String>, String)],
    objects: &mut BTreeMap<String, Vec<u8>>,
) -> Result<String> {
    let mut blobs: BTreeMap<String, String> = BTreeMap::new();
    let mut dirs: BTreeMap<String, Vec<(Vec<String>, String)>> = BTreeMap::new();
    for (segments, blob) in entries {
        match segments.split_first() {
            Some((name, [])) => {
                if dirs.contains_key(name) || blobs.insert(name.clone(), blob.clone()).is_some() {
                    return Err(error(
                        OutcomeCode::InvalidCandidate,
                        format!("tree entry {name:?} is both a file and a directory"),
                    ));
                }
            }
            Some((name, rest)) => {
                if blobs.contains_key(name) {
                    return Err(error(
                        OutcomeCode::InvalidCandidate,
                        format!("tree entry {name:?} is both a file and a directory"),
                    ));
                }
                dirs.entry(name.clone())
                    .or_default()
                    .push((rest.to_vec(), blob.clone()));
            }
            None => {
                return Err(error(
                    OutcomeCode::InvalidCandidate,
                    "tree entry has an empty path",
                ))
            }
        }
    }

    let mut children: Vec<Value> = Vec::new();
    for (name, hash) in &blobs {
        children.push(json!({"hash": hash, "kind": "blob", "name": name}));
    }
    for (name, sub) in &dirs {
        let hash = build_level(sub, objects)?;
        children.push(json!({"hash": hash, "kind": "tree", "name": name}));
    }
    children.sort_by_key(|entry| entry["name"].as_str().unwrap_or_default().to_string());

    let (hash, payload) = hash_json(ObjectKind::Tree, &json!({ "entries": children }))?;
    objects.insert(hash.clone(), payload);
    Ok(hash)
}

/// Flatten a tree back into a path-to-blob mapping, given an object reader.
pub fn flatten_tree(
    root: &str,
    read: &mut dyn FnMut(&str) -> Result<Value>,
) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    flatten_into(root, "", read, &mut out)?;
    Ok(out)
}

fn flatten_into(
    hash: &str,
    prefix: &str,
    read: &mut dyn FnMut(&str) -> Result<Value>,
    out: &mut BTreeMap<String, String>,
) -> Result<()> {
    let value = read(hash)?;
    let entries = value["entries"].as_array().ok_or_else(|| {
        error(OutcomeCode::StoreIntegrity, format!("tree {hash} has no entries array"))
    })?;
    for entry in entries {
        let name = entry["name"].as_str().ok_or_else(|| {
            error(OutcomeCode::StoreIntegrity, format!("tree {hash} entry has no name"))
        })?;
        let child = entry["hash"].as_str().ok_or_else(|| {
            error(OutcomeCode::StoreIntegrity, format!("tree {hash} entry has no hash"))
        })?;
        let path = if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix}/{name}")
        };
        match entry["kind"].as_str() {
            Some("blob") => {
                out.insert(path, child.to_string());
            }
            Some("tree") => flatten_into(child, &path, read, out)?,
            other => {
                return Err(error(
                    OutcomeCode::StoreIntegrity,
                    format!("tree {hash} entry has unknown kind {other:?}"),
                ))
            }
        }
    }
    Ok(())
}
