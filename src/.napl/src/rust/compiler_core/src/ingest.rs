//! Candidate ingestion: untrusted bytes become immutable content-addressed blobs.
//!
//! Ingestion is the first step of commit and the only step that touches the
//! candidate directory. Everything downstream reads blobs back out of the store,
//! so a candidate that mutates itself mid-commit cannot change what gets
//! installed.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::error::{error, io_error, OutcomeCode, Result};
use crate::hash::ObjectKind;
use crate::paths::{normalize_path_key, relative_canonical};
use crate::store::{get_object, put_object, Store};
use crate::tree::{build_tree, TreeObject};

/// Resource bounds applied to a candidate before any of it is trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_entries: usize,
    pub max_entry_bytes: usize,
    pub max_total_bytes: usize,
}

/// The default candidate bounds.
pub fn default_limits() -> Limits {
    Limits {
        max_entries: 4096,
        max_entry_bytes: 4 * 1024 * 1024,
        max_total_bytes: 64 * 1024 * 1024,
    }
}

/// An ingested candidate: its blobs, its bytes read back from the store, its tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// Canonical path to blob hash.
    pub manifest: BTreeMap<String, String>,
    /// Canonical path to the bytes as read back out of the store.
    pub files: BTreeMap<String, Vec<u8>>,
    /// The candidate tree hash.
    pub tree_hash: String,
    /// Tree objects that must be published alongside the blobs.
    pub tree_objects: Vec<TreeObject>,
}

/// Ingest a candidate directory into the store.
pub fn ingest_candidate(store: &Store, dir: &Path, limits: Limits) -> Result<Candidate> {
    if !dir.is_dir() {
        return Err(error(
            OutcomeCode::InvalidCandidate,
            format!("candidate {} is not a directory", dir.display()),
        ));
    }
    let mut collected: Vec<(String, std::path::PathBuf)> = Vec::new();
    scan(dir, dir, &mut collected)?;
    collected.sort();

    if collected.len() > limits.max_entries {
        return Err(error(
            OutcomeCode::ResourceLimit,
            format!("candidate has {} entries, limit is {}", collected.len(), limits.max_entries),
        ));
    }

    let mut keys: BTreeSet<String> = BTreeSet::new();
    for (path, _) in &collected {
        let key = normalize_path_key(path);
        if !keys.insert(key.clone()) {
            return Err(error(
                OutcomeCode::InvalidCandidate,
                format!("candidate paths collide after normalization as {key:?}"),
            ));
        }
    }

    let mut total = 0usize;
    let mut manifest: BTreeMap<String, String> = BTreeMap::new();
    for (path, full) in &collected {
        let meta = std::fs::symlink_metadata(full).map_err(|e| io_error("stat candidate entry", full, &e))?;
        let len = meta.len() as usize;
        if len > limits.max_entry_bytes {
            return Err(error(
                OutcomeCode::ResourceLimit,
                format!("candidate entry {path} is {len} bytes, limit is {}", limits.max_entry_bytes),
            ));
        }
        total += len;
        if total > limits.max_total_bytes {
            return Err(error(
                OutcomeCode::ResourceLimit,
                format!("candidate exceeds {} total bytes", limits.max_total_bytes),
            ));
        }
        let bytes = std::fs::read(full).map_err(|e| io_error("read candidate entry", full, &e))?;
        let hash = put_object(store, ObjectKind::Blob, &bytes)?;
        manifest.insert(path.clone(), hash);
    }

    // Read every blob back: later steps must never depend on the candidate directory.
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for (path, hash) in &manifest {
        let (kind, payload) = get_object(store, hash)?;
        if kind != ObjectKind::Blob {
            return Err(error(
                OutcomeCode::StoreIntegrity,
                format!("ingested {path} is not a blob"),
            ));
        }
        files.insert(path.clone(), payload);
    }

    let (tree_hash, tree_objects) = build_tree(&manifest)?;
    Ok(Candidate {
        manifest,
        files,
        tree_hash,
        tree_objects,
    })
}

fn scan(root: &Path, dir: &Path, out: &mut Vec<(String, std::path::PathBuf)>) -> Result<()> {
    let entries = std::fs::read_dir(dir).map_err(|e| io_error("read candidate directory", dir, &e))?;
    let mut children: Vec<std::path::PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| io_error("read candidate entry", dir, &e))?;
        children.push(entry.path());
    }
    children.sort();
    for child in children {
        let meta = std::fs::symlink_metadata(&child)
            .map_err(|e| io_error("stat candidate entry", &child, &e))?;
        let file_type = meta.file_type();
        if file_type.is_symlink() {
            return Err(error(
                OutcomeCode::InvalidCandidate,
                format!("candidate contains a link: {}", child.display()),
            ));
        }
        if file_type.is_dir() {
            scan(root, &child, out)?;
        } else if file_type.is_file() {
            let rel = relative_canonical(root, &child, OutcomeCode::InvalidCandidate)?;
            out.push((rel, child));
        } else {
            return Err(error(
                OutcomeCode::InvalidCandidate,
                format!("candidate contains a non-regular entry: {}", child.display()),
            ));
        }
    }
    Ok(())
}

/// Publish the tree objects that describe an ingested candidate.
pub fn publish_tree(store: &Store, candidate: &Candidate) -> Result<()> {
    for object in &candidate.tree_objects {
        put_object(store, ObjectKind::Tree, &object.payload)?;
    }
    Ok(())
}
