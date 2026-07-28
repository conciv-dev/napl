//! Deterministic fixtures shared by the pure-compiler test suites.
//!
//! There is no filesystem here and no clock: a store is a map, a workspace is a
//! list of parsed sources, and a candidate is a list of entries. That is the
//! same seam the binary uses, so a test exercises the real derivation rather
//! than a stand-in for it.

#![allow(dead_code)]

use std::collections::BTreeMap;

use napl::candidate::{ingest, Candidate, EntryKind, ScannedEntry};
use napl::error::Result;
use napl::source::{parse_source, SourceModule};
use napl::store_view::ObjectSource;
use napl_store::store_hash::{envelope_bytes, object_name, ObjectKind};
use serde_json::Value;

/// An in-memory object store.
#[derive(Debug, Default, Clone)]
pub struct MemStore {
    pub objects: BTreeMap<String, Vec<u8>>,
    pub head: Option<String>,
}

impl MemStore {
    pub fn new() -> MemStore {
        MemStore::default()
    }

    pub fn put(&mut self, kind: ObjectKind, payload: &[u8]) -> String {
        let name = object_name(kind, payload);
        self.objects
            .insert(name.clone(), envelope_bytes(kind, payload));
        name
    }

    pub fn put_json(&mut self, kind: ObjectKind, value: &Value) -> String {
        self.put(kind, &napl::canon::canonical_bytes(value))
    }

    /// Corrupt one object's bytes without changing its name.
    pub fn flip_byte(&mut self, name: &str) {
        if let Some(bytes) = self.objects.get_mut(name) {
            let last = bytes.len() - 1;
            bytes[last] ^= 0xff;
        }
    }
}

impl ObjectSource for MemStore {
    fn envelope(&self, name: &str) -> Result<Option<Vec<u8>>> {
        Ok(self.objects.get(name).cloned())
    }

    fn head(&self) -> Result<Option<String>> {
        Ok(self.head.clone())
    }

    fn names(&self) -> Result<Vec<String>> {
        Ok(self.objects.keys().cloned().collect())
    }
}

/// A source file with the given frontmatter and body.
pub fn source(module: &str, deps: &[&str], body: &str) -> SourceModule {
    let deps = deps
        .iter()
        .map(|d| format!("\"{d}\""))
        .collect::<Vec<String>>()
        .join(", ");
    let text = format!("---\nmodule: {module}\ndeps: [{deps}]\ntargets: [rust]\n---\n{body}\n");
    parse_source(&format!("crates/{module}/{module}.napl"), &text).expect("fixture source parses")
}

/// A source file that also declares reachability roots.
pub fn source_with_roots(module: &str, deps: &[&str], roots: &[&str], body: &str) -> SourceModule {
    let deps = deps
        .iter()
        .map(|d| format!("\"{d}\""))
        .collect::<Vec<String>>()
        .join(", ");
    let roots = roots
        .iter()
        .map(|r| format!("\"{r}\""))
        .collect::<Vec<String>>()
        .join(", ");
    let text = format!(
        "---\nmodule: {module}\ndeps: [{deps}]\nroots: [{roots}]\ntargets: [rust]\n---\n{body}\n"
    );
    parse_source(&format!("crates/{module}/{module}.napl"), &text).expect("fixture source parses")
}

/// Two modules: a leaf and its consumer.
pub fn fixture_two_modules() -> Vec<SourceModule> {
    vec![
        source("base", &[], "Expose a greeting."),
        source("consumer", &["base"], "Use the greeting."),
    ]
}

/// Three modules in a chain: leaf, middle, top.
pub fn fixture_chain_three() -> Vec<SourceModule> {
    vec![
        source("leaf", &[], "The leaf."),
        source("middle", &["leaf"], "The middle."),
        source("top", &["middle"], "The top."),
    ]
}

/// The crate directory a fixture module's prompt sits in, and so its placement.
pub fn placement(module: &str) -> String {
    format!("crates/{module}")
}

/// A candidate directory for a rust module, as entries.
pub fn rust_candidate(module: &str, lib: &str) -> Candidate {
    let root = placement(module);
    entries_candidate(&[
        (
            format!("{root}/Cargo.toml"),
            format!("[package]\nname = \"{module}\"\n"),
        ),
        (format!("{root}/src/lib.rs"), lib.to_string()),
    ])
}

/// Turn `(path, text)` pairs into an ingested candidate.
pub fn entries_candidate(files: &[(String, String)]) -> Candidate {
    let entries: Vec<ScannedEntry> = files
        .iter()
        .map(|(path, text)| ScannedEntry {
            path: path.clone(),
            kind: EntryKind::File,
            bytes: text.as_bytes().to_vec(),
        })
        .collect();
    ingest(&entries, napl::candidate::default_limits()).expect("fixture candidate ingests")
}
