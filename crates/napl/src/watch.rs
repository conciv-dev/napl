use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::canon::canonical_bytes;
use crate::cli::{resolve_workspace, CliResult};
use crate::compile::compile;
use crate::disk;
use crate::error::{CompilerError, Result};
use crate::source::SOURCE_EXTENSION;
use crate::workspace::discover_sources;

/// `napl watch`: an I/O shell around the pure compile derivation.
///
/// It observes the workspace's prompt files and re-runs `napl compile` when
/// their content changes, emitting each result to stdout as the bytes `compile`
/// emits. It publishes nothing: no semantic writes, no store mutation, no locks
/// held between runs. A malformed prompt is reported as a diagnostic and the
/// loop keeps running; stopping the process is the only way to end it, and
/// stopping it loses nothing.
pub(crate) fn run_watch(cwd: &Path, args: &[String]) -> Result<CliResult> {
    let workspace = resolve_workspace(cwd, args)?;
    let mut previous = String::new();
    loop {
        let (digest, output) = poll(&workspace, &previous);
        previous = digest;
        if let Some(value) = output {
            let mut line = canonical_bytes(&value);
            line.push(b'\n');
            emit(&line);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// One observation. Returns the current content digest of the workspace's
/// prompts and, when that digest differs from `previous`, the compile result to
/// emit. Change detection is by content hash, never by timestamp, so a save
/// that leaves bytes identical produces no recompile.
pub fn poll(workspace: &Path, previous: &str) -> (String, Option<Value>) {
    let digest = prompt_digest(workspace);
    if digest == previous {
        return (digest, None);
    }
    (digest, Some(recompile(workspace)))
}

/// Re-derive the compile artifact, folding a malformed workspace into a
/// diagnostic value rather than an error, so the watcher never dies on bad
/// input.
pub fn recompile(workspace: &Path) -> Value {
    match discover_sources(workspace) {
        Ok(sources) => {
            let store = disk::open(workspace);
            match compile(&store, &sources, "rust", None) {
                Ok(artifact) => artifact.value,
                Err(err) => diagnostic(&err),
            }
        }
        Err(err) => diagnostic(&err),
    }
}

fn diagnostic(err: &CompilerError) -> Value {
    json!({
        "contractVersion": crate::version::CONTRACT_VERSION,
        "diagnostic": err.detail,
        "outcome": crate::error::outcome_slug(err.code),
        "watch": "diagnostic",
    })
}

/// A content digest over every prompt file in the workspace, keyed by raw bytes
/// so a malformed prompt still participates in change detection.
fn prompt_digest(workspace: &Path) -> String {
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    collect_prompts(workspace, workspace, &mut files);
    let mut hasher = Sha256::new();
    for (path, bytes) in &files {
        hasher.update((path.len() as u64).to_le_bytes());
        hasher.update(path.as_bytes());
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn collect_prompts(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if name.starts_with('.') || name == "node_modules" || name == "target" {
                continue;
            }
            collect_prompts(root, &path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some(SOURCE_EXTENSION) {
            if let Ok(bytes) = std::fs::read(&path) {
                let key = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(key, bytes);
            }
        }
    }
}

fn emit(bytes: &[u8]) {
    use std::io::Write as _;
    let stdout = std::io::stdout();
    let mut lock = stdout.lock();
    let _ = lock.write_all(bytes);
    let _ = lock.flush();
}
