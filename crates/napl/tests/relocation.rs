mod common;

use std::collections::BTreeMap;

use common::{scratch, write};
use napl::cli::run_cli;
use napl::mv::{relative_dir, relocate_files};

#[test]
fn relocate_files_re_roots_a_modules_source_tree() {
    // Manifests are user-owned seams and never appear in committed output, so a
    // relocation only re-roots the source tree; it rewrites no manifest.
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    files.insert("napl/src/lib.rs".to_string(), b"pub fn x() {}\n".to_vec());
    files.insert("napl/src/api.rs".to_string(), b"pub fn y() {}\n".to_vec());

    let out = relocate_files(&files, "napl", "crates/napl").unwrap();

    assert_eq!(out["crates/napl/src/lib.rs"], b"pub fn x() {}\n");
    assert_eq!(out["crates/napl/src/api.rs"], b"pub fn y() {}\n");
    assert!(!out.contains_key("napl/src/lib.rs"), "old paths are gone");
    assert_eq!(out.len(), 2);
}

#[test]
fn relative_dir_expresses_paths_between_workspace_directories() {
    assert_eq!(relative_dir("crates/napl", "crates/napl-store"), "../napl-store");
    assert_eq!(relative_dir("crates/napl", "crates/napl"), ".");
    assert_eq!(relative_dir("crates/deep/a", "crates/b"), "../../b");
    assert_eq!(relative_dir("a", "b/c"), "../b/c");
}

#[test]
fn a_command_discovers_the_workspace_from_a_nested_working_directory() {
    let s = scratch("walkup");
    let root = s.root.join("repo");
    std::fs::create_dir_all(root.join(".napl")).unwrap();
    write(
        &root.join("thing.napl"),
        "---\nmodule: thing\ndeps: []\ntargets: [rust]\n---\nA thing.\n",
    );
    let nested = root.join("crates").join("thing").join("src");
    std::fs::create_dir_all(&nested).unwrap();

    let result = run_cli(&nested, &["status".to_string(), "rust".to_string()]);
    assert_eq!(
        result.exit_code,
        0,
        "walk-up status from a nested cwd: {}",
        String::from_utf8_lossy(&result.stdout)
    );
    let text = String::from_utf8_lossy(&result.stdout);
    assert!(text.contains("thing"), "the discovered module is present: {text}");
}

#[test]
fn discovery_never_descends_into_a_nested_workspace_or_node_modules() {
    let s = scratch("nested-ws");
    let root = s.root.join("outer");
    std::fs::create_dir_all(root.join(".napl")).unwrap();
    write(
        &root.join("crates/thing/thing.napl"),
        "---\nmodule: thing\ndeps: []\ntargets: [rust]\n---\nThing.\n",
    );
    let nested = root.join("examples/inner");
    std::fs::create_dir_all(nested.join(".napl")).unwrap();
    write(
        &nested.join("bad-name.napl"),
        "---\nmodule: bad-name\ndeps: []\ntargets: [react]\n---\nInvalid.\n",
    );
    write(
        &root.join("node_modules/pkg/also-bad.napl"),
        "---\nmodule: also-bad\ndeps: []\ntargets: [react]\n---\nInvalid.\n",
    );

    let modules = napl::workspace::discover_sources(&root)
        .expect("the nested workspace and node_modules are invisible to the outer workspace");
    let names: Vec<String> = modules.iter().map(|m| m.module.clone()).collect();
    assert_eq!(names, vec!["thing".to_string()]);
}

#[test]
fn a_command_outside_any_workspace_fails_rather_than_guessing() {
    let s = scratch("no-workspace");
    let bare = s.root.join("bare");
    std::fs::create_dir_all(&bare).unwrap();
    let result = run_cli(&bare, &["status".to_string(), "rust".to_string()]);
    assert_ne!(result.exit_code, 0, "no ancestor .napl means no workspace");
}
