mod common;

use std::collections::BTreeMap;

use common::{scratch, write};
use napl::cli::run_cli;
use napl::mv::{relative_dir, relocate_files};
use napl::target::builtin_target;

#[test]
fn mv_recomputes_manifest_relative_dependency_paths() {
    let target = builtin_target("rust").unwrap();
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    files.insert(
        "napl/Cargo.toml".to_string(),
        b"[package]\nname = \"napl\"\n\n[dependencies.napl-store]\npath = \"../../napl-store\"\n"
            .to_vec(),
    );
    files.insert("napl/src/lib.rs".to_string(), b"pub fn x() {}\n".to_vec());

    let mut placements: BTreeMap<String, String> = BTreeMap::new();
    placements.insert("napl-store".to_string(), "crates/napl-store".to_string());
    placements.insert("napl".to_string(), "crates/napl".to_string());

    let out = relocate_files(&files, "napl", "crates/napl", &target, &placements).unwrap();

    let manifest = String::from_utf8(out["crates/napl/Cargo.toml"].clone()).unwrap();
    assert!(
        manifest.contains("path = \"../napl-store\""),
        "the relative path is recomputed from the destination: {manifest}"
    );
    assert!(
        !manifest.contains("../../napl-store"),
        "the stale relative path is gone: {manifest}"
    );
    assert_eq!(out["crates/napl/src/lib.rs"], b"pub fn x() {}\n");
    assert!(!out.contains_key("napl/Cargo.toml"), "old paths are gone");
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

    let result = run_cli(&nested, &["compile".to_string(), "rust".to_string()]);
    assert_eq!(
        result.exit_code,
        0,
        "walk-up compile from a nested cwd: {}",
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
    let result = run_cli(&bare, &["compile".to_string(), "rust".to_string()]);
    assert_ne!(result.exit_code, 0, "no ancestor .napl means no workspace");
}
