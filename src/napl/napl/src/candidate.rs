//! Candidate ingestion: untrusted bytes become immutable content-addressed
//! blobs.
//!
//! Ingestion is the first step of commit and the only step that looks at the
//! candidate at all. Everything downstream reads the ingested bytes, so a
//! candidate that mutates itself mid-commit cannot change what gets installed.
//! The scan itself is a syscall the binary makes; every decision about what the
//! scan found is made here, where it is a pure function of the entry list.

use std::collections::{BTreeMap, BTreeSet};

use napl_store::store_hash::{object_name, ObjectKind};
use napl_store::store_tree::Tree;

use crate::error::{error, OutcomeCode, Result};
use crate::paths::{check_canonical_path, normalize_path_key};
use crate::trees::tree_of;

/// What the scan found at a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    /// A symbolic or hard link: never ingested.
    Link,
    /// A device, socket, or fifo: never ingested.
    Device,
}

/// One entry the binary's scan produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScannedEntry {
    /// The path as the scan spelled it, relative to the candidate directory.
    pub path: String,
    pub kind: EntryKind,
    pub bytes: Vec<u8>,
}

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

/// An ingested candidate: its blobs, its bytes, and its tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// Canonical path to blob hash.
    pub manifest: BTreeMap<String, String>,
    /// Canonical path to bytes, as ingested.
    pub files: BTreeMap<String, Vec<u8>>,
    /// The candidate tree hash.
    pub tree_hash: String,
    /// Tree objects that must be published alongside the blobs.
    pub tree_objects: BTreeMap<String, Tree>,
}

/// Turn a scan into an ingested candidate, or reject it.
pub fn ingest(entries: &[ScannedEntry], limits: Limits) -> Result<Candidate> {
    if entries.len() > limits.max_entries {
        return Err(error(
            OutcomeCode::ResourceLimit,
            format!(
                "candidate has {} entries, limit is {}",
                entries.len(),
                limits.max_entries
            ),
        ));
    }

    for entry in entries {
        match entry.kind {
            EntryKind::File => {}
            EntryKind::Link => {
                return Err(error(
                    OutcomeCode::InvalidCandidate,
                    format!("candidate contains a link: {}", entry.path),
                ))
            }
            EntryKind::Device => {
                return Err(error(
                    OutcomeCode::InvalidCandidate,
                    format!("candidate contains a non-regular entry: {}", entry.path),
                ))
            }
        }
        check_canonical_path(&entry.path, OutcomeCode::InvalidCandidate)?;
    }

    let mut keys: BTreeSet<String> = BTreeSet::new();
    for entry in entries {
        let key = normalize_path_key(&entry.path);
        if !keys.insert(key.clone()) {
            return Err(error(
                OutcomeCode::InvalidCandidate,
                format!("candidate paths collide after normalization as {key:?}"),
            ));
        }
    }

    let mut total = 0usize;
    let mut manifest: BTreeMap<String, String> = BTreeMap::new();
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    // Sorted iteration: the resource-limit verdict must not depend on the order
    // the filesystem happened to enumerate.
    let mut sorted: Vec<&ScannedEntry> = entries.iter().collect();
    sorted.sort_by(|a, b| a.path.cmp(&b.path));
    for entry in sorted {
        let len = entry.bytes.len();
        if len > limits.max_entry_bytes {
            return Err(error(
                OutcomeCode::ResourceLimit,
                format!(
                    "candidate entry {} is {len} bytes, limit is {}",
                    entry.path, limits.max_entry_bytes
                ),
            ));
        }
        total += len;
        if total > limits.max_total_bytes {
            return Err(error(
                OutcomeCode::ResourceLimit,
                format!("candidate exceeds {} total bytes", limits.max_total_bytes),
            ));
        }
        manifest.insert(
            entry.path.clone(),
            object_name(ObjectKind::Blob, &entry.bytes),
        );
        files.insert(entry.path.clone(), entry.bytes.clone());
    }

    let built = tree_of(&manifest)?;
    Ok(Candidate {
        manifest,
        files,
        tree_hash: built.root,
        tree_objects: built.objects,
    })
}
