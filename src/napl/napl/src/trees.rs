//! Merkle trees over owned output, built with `napl-store`'s tree model.
//!
//! The store already owns the git-style tree object, its canonical ordering, and
//! its differ. This module only adapts the compiler's `path -> blob` manifests
//! into that model and back.

use std::collections::BTreeMap;

use napl_store::store_tree::{build_tree, BuiltTree, TreeFile, FILE_MODE};

use crate::error::{error, OutcomeCode, Result};

/// Build the tree objects describing a `path -> blob` manifest.
pub fn tree_of(manifest: &BTreeMap<String, String>) -> Result<BuiltTree> {
    let files: Vec<TreeFile> = manifest
        .iter()
        .map(|(path, hash)| TreeFile {
            path: path.clone(),
            hash: hash.clone(),
            mode: FILE_MODE,
        })
        .collect();
    build_tree(&files).map_err(|e| {
        error(
            OutcomeCode::InvalidCandidate,
            format!("candidate paths do not form a tree: {e}"),
        )
    })
}

/// The identity of the empty tree.
pub fn empty_tree_hash() -> String {
    build_tree(&[]).expect("the empty tree always builds").root
}
