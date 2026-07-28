//! A disposable workspace on a real filesystem, and the CLI driver.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use napl::cli::{run_cli, CliResult};
use serde_json::Value;

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A temporary directory that removes itself.
#[derive(Debug)]
pub struct Scratch {
    pub root: PathBuf,
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Create a fresh scratch directory named after this process and a counter, so
/// two tests in the same binary never collide.
pub fn scratch(label: &str) -> Scratch {
    let unique = NEXT.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!(
        "napl-test-{}-{label}-{unique}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scratch directory is creatable");
    Scratch { root }
}

/// Write a file, creating parents.
pub fn write(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("parent is creatable");
    }
    std::fs::write(path, contents).expect("file is writable");
}

/// Read a file as text.
pub fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Write a `.napl` source into a workspace, inside its crate directory.
pub fn napl_source(workspace: &Path, module: &str, deps: &[&str], body: &str) {
    let deps = deps.join(", ");
    write(
        &workspace.join(placement(module)).join(format!("{module}.napl")),
        &format!("---\nmodule: {module}\ndeps: [{deps}]\ntargets: [rust]\n---\n{body}\n"),
    );
}

/// Write a `.napl` source that also declares reachability roots.
pub fn napl_source_with_roots(
    workspace: &Path,
    module: &str,
    deps: &[&str],
    roots: &[&str],
    body: &str,
) {
    let deps = deps.join(", ");
    let roots = roots.join(", ");
    write(
        &workspace.join(placement(module)).join(format!("{module}.napl")),
        &format!(
            "---\nmodule: {module}\ndeps: [{deps}]\nroots: [{roots}]\ntargets: [rust]\n---\n{body}\n"
        ),
    );
}

/// The crate directory a module's prompt sits in, and so its placement.
pub fn placement(module: &str) -> String {
    format!("crates/{module}")
}

/// Lay out a candidate directory for a rust module and return its path.
///
/// The module source is written to an owned file rather than the crate root
/// `lib.rs`, which is a derived projection no module may carry.
pub fn rust_candidate(scratch: &Scratch, label: &str, module: &str, lib: &str) -> PathBuf {
    let dir = scratch.root.join(format!("candidate-{label}"));
    let _ = std::fs::remove_dir_all(&dir);
    let root = placement(module);
    write(
        &dir.join(&root).join("Cargo.toml"),
        &format!("[package]\nname = \"{module}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
    );
    write(&dir.join(&root).join("src").join("api.rs"), lib);
    dir
}

/// Run one CLI invocation against a workspace.
pub fn napl(workspace: &Path, args: &[&str]) -> CliResult {
    let mut full: Vec<String> = vec!["--workspace".to_string(), display(workspace)];
    full.extend(args.iter().map(|a| a.to_string()));
    run_cli(workspace, &full)
}

/// Run one CLI invocation and parse its stdout as JSON, asserting success.
pub fn napl_json(workspace: &Path, args: &[&str]) -> Value {
    let result = napl(workspace, args);
    assert_eq!(
        result.exit_code,
        0,
        "{args:?} failed: {}",
        String::from_utf8_lossy(&result.stdout)
    );
    serde_json::from_slice(&result.stdout).expect("command emits JSON")
}

/// Draft a receipt for a candidate, optionally splicing in a reported block,
/// and return the path it was written to.
pub fn draft(
    scratch: &Scratch,
    workspace: &Path,
    label: &str,
    module: &str,
    candidate: &Path,
    reported: Option<Value>,
) -> PathBuf {
    let mut receipt = napl_json(
        workspace,
        &[
            "draft-receipt",
            "--target",
            "rust",
            "--module",
            module,
            "--candidate",
            &display(candidate),
        ],
    );
    if let Some(reported) = reported {
        receipt["reported"] = reported;
    }
    let path = scratch.root.join(format!("receipt-{label}.json"));
    write(&path, &String::from_utf8(canonical(&receipt)).unwrap());
    path
}

/// Draft and commit in one step.
pub fn commit(
    scratch: &Scratch,
    workspace: &Path,
    label: &str,
    module: &str,
    candidate: &Path,
) -> CliResult {
    let receipt = draft(scratch, workspace, label, module, candidate, None);
    napl(
        workspace,
        &[
            "commit",
            "--receipt",
            &display(&receipt),
            "--candidate",
            &display(candidate),
            "--no-verify",
        ],
    )
}

/// Commit with an attribution update supplied through the guarded path.
pub fn commit_with_attribution(
    scratch: &Scratch,
    workspace: &Path,
    label: &str,
    module: &str,
    candidate: &Path,
    attribution: &str,
) -> CliResult {
    let receipt = draft(scratch, workspace, label, module, candidate, None);
    let attribution_path = scratch.root.join(format!("attribution-{label}.yaml"));
    write(&attribution_path, attribution);
    napl(
        workspace,
        &[
            "commit",
            "--receipt",
            &display(&receipt),
            "--candidate",
            &display(candidate),
            "--attribution",
            &display(&attribution_path),
        ],
    )
}

/// Commit and assert it succeeded, returning the outcome payload.
pub fn commit_ok(
    scratch: &Scratch,
    workspace: &Path,
    label: &str,
    module: &str,
    candidate: &Path,
) -> Value {
    let result = commit(scratch, workspace, label, module, candidate);
    assert_eq!(
        result.exit_code,
        0,
        "commit of {module} failed: {}",
        String::from_utf8_lossy(&result.stdout)
    );
    serde_json::from_slice(&result.stdout).expect("commit emits JSON")
}

/// Canonical bytes, so a test writes exactly what the compiler would read back.
pub fn canonical(value: &Value) -> Vec<u8> {
    napl::canon::canonical_bytes(value)
}

/// A path as the CLI spells it.
pub fn display(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The store's current head, or `None`.
pub fn head(workspace: &Path) -> Option<String> {
    use napl::store_view::ObjectSource;
    napl::disk::open(workspace).head().expect("head is readable")
}
