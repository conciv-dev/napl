//! `napl store migrate`, and the backend selection it switches on.
//!
//! Every case builds its own throwaway git repository, so nothing here reads or
//! depends on the repository this suite happens to run inside.

mod common;

use common::{commit_ok, napl, napl_source, rust_candidate, scratch, Scratch};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const BASE_LIB: &str = "pub fn greet() -> &'static str { \"hi\" }\n";
const NEXT_LIB: &str = "pub fn greet() -> &'static str { \"hello\" }\n";

/// A workspace with two modules, optionally inside a repository of its own.
fn workspace(label: &str, repository: bool) -> (Scratch, PathBuf) {
    let scratch = scratch(label);
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    if repository {
        gix::init(&ws).expect("a repository is creatable");
    }
    napl_source(&ws, "leaf", &[], "The leaf.");
    napl_source(&ws, "consumer", &["leaf"], "The consumer.");
    (scratch, ws)
}

/// Every file the tracked object layout holds, by relative path.
fn tracked_objects(ws: &Path) -> BTreeMap<String, Vec<u8>> {
    let root = ws.join(".napl/store/objects");
    let mut out = BTreeMap::new();
    let mut stack = vec![root.clone()];
    while let Some(directory) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if let Ok(bytes) = std::fs::read(&path) {
                let key = path.strip_prefix(&root).unwrap().to_string_lossy().into_owned();
                out.insert(key, bytes);
            }
        }
    }
    out
}

fn migrate(ws: &Path) -> (i32, Value) {
    let result = napl(ws, &["store", "migrate"]);
    let payload = serde_json::from_slice(&result.stdout).expect("migrate emits JSON");
    (result.exit_code, payload)
}

fn branch_exists(ws: &Path) -> bool {
    ws.join(".git/refs/heads/napl-store").exists()
}

#[test]
fn store_migrate_refuses_outside_a_git_repository_and_refuses_a_second_time_inside_one() {
    let (scratch, gitless) = workspace("migrate-gitless", false);
    let candidate = rust_candidate(&scratch, "leaf", "leaf", BASE_LIB);
    commit_ok(&scratch, &gitless, "leaf", "leaf", &candidate);

    let (code, payload) = migrate(&gitless);
    assert_ne!(code, 0, "a gitless workspace has nowhere to migrate to");
    assert_eq!(payload["outcome"], json!("refused"));
    assert_eq!(payload["reason"], json!("not-a-git-repository"));
    assert!(
        !gitless.join(".git").exists(),
        "the refusal created no repository"
    );

    let (scratch, ws) = workspace("migrate-twice", true);
    let candidate = rust_candidate(&scratch, "leaf", "leaf", BASE_LIB);
    commit_ok(&scratch, &ws, "leaf", "leaf", &candidate);

    let (first, _) = migrate(&ws);
    assert_eq!(first, 0, "the first migration succeeds");
    assert!(branch_exists(&ws), "the branch came into existence");

    let (second, payload) = migrate(&ws);
    assert_ne!(second, 0, "migration is one-shot");
    assert_eq!(payload["outcome"], json!("refused"));
    assert_eq!(payload["reason"], json!("already-migrated"));
    assert!(branch_exists(&ws), "and the branch was created exactly once");
}

#[test]
fn a_migrated_workspace_answers_identically_and_leaves_the_tracked_files_alone() {
    let (scratch, ws) = workspace("migrate-parity", true);
    let candidate = rust_candidate(&scratch, "leaf", "leaf", BASE_LIB);
    commit_ok(&scratch, &ws, "leaf", "leaf", &candidate);

    let before_status = napl(&ws, &["status"]).stdout;
    let before_objects = tracked_objects(&ws);
    assert!(
        !before_objects.is_empty(),
        "the tracked layout holds the committed objects"
    );

    let (code, payload) = migrate(&ws);
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&payload.to_string().into_bytes()));
    assert_eq!(payload["outcome"], json!("migrated"));
    assert_eq!(
        payload["objects"].as_u64().unwrap() as usize,
        before_objects.len(),
        "every tracked object crossed over"
    );
    assert_eq!(
        payload["readyToLeaveWorkingTree"]["removalCommand"],
        json!("git rm -r .napl/store/objects")
    );

    assert_eq!(
        tracked_objects(&ws),
        before_objects,
        "migration touched no tracked file"
    );
    assert_eq!(
        napl(&ws, &["status"]).stdout,
        before_status,
        "status answers identically through the git provider"
    );

    let fsck = napl(&ws, &["fsck"]);
    assert_eq!(fsck.exit_code, 0, "fsck is healthy after migration");
    let findings: Value = serde_json::from_slice(&fsck.stdout).unwrap();
    assert_eq!(findings["findings"], json!([]));

    // Reading through the git provider proves the objects, not the files: the
    // whole point of the flip is that these bytes no longer need the tree.
    let head = std::fs::read_to_string(ws.join(".napl/store/HEAD")).unwrap();
    let shown = napl(&ws, &["cat-file", head.trim()]);
    assert_eq!(shown.exit_code, 0, "the head object reads back out of git");
    assert!(!shown.stdout.is_empty());
}

#[test]
fn a_commit_into_a_migrated_workspace_lands_its_objects_on_the_branch() {
    let (scratch, ws) = workspace("migrate-then-commit", true);
    let first = rust_candidate(&scratch, "leaf", "leaf", BASE_LIB);
    commit_ok(&scratch, &ws, "leaf", "leaf", &first);
    let (code, _) = migrate(&ws);
    assert_eq!(code, 0);

    let tracked_before = tracked_objects(&ws);
    let head_before = std::fs::read_to_string(ws.join(".napl/store/HEAD")).unwrap();

    let second = rust_candidate(&scratch, "leaf-2", "leaf", NEXT_LIB);
    let payload = commit_ok(&scratch, &ws, "leaf-2", "leaf", &second);
    assert_eq!(payload["outcome"], json!("success"));

    let head_after = std::fs::read_to_string(ws.join(".napl/store/HEAD")).unwrap();
    assert_ne!(head_after, head_before, "the tracked HEAD file moved");
    assert_eq!(
        tracked_objects(&ws),
        tracked_before,
        "the commit added no loose object file to the working tree"
    );

    let status = napl(&ws, &["status"]);
    assert_eq!(status.exit_code, 0);
    let value: Value = serde_json::from_slice(&status.stdout).unwrap();
    assert_eq!(
        value["head"].as_str().unwrap(),
        head_after.trim(),
        "status reads the tracked head, not the branch trailer"
    );

    let fsck = napl(&ws, &["fsck"]);
    assert_eq!(
        fsck.exit_code, 0,
        "the store is healthy with its new objects in git: {}",
        String::from_utf8_lossy(&fsck.stdout)
    );
}
