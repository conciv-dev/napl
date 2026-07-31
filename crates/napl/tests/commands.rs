//! The porcelain additions: `napl init`, `napl watch`, and `napl q`.

mod common;

use common::{commit_ok, napl, napl_source, rust_candidate, scratch, write};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const BASE_LIB: &str = "pub fn greet() -> &'static str { \"hi\" }\n";

fn two_modules(label: &str) -> (common::Scratch, PathBuf) {
    let scratch = scratch(label);
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    napl_source(&ws, "leaf", &[], "The leaf.");
    napl_source(&ws, "consumer", &["leaf"], "The consumer.");
    (scratch, ws)
}

/// A byte snapshot of every file under the store.
fn store_snapshot(ws: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    collect(&ws.join(".napl").join("store"), &ws.join(".napl").join("store"), &mut out);
    out
}

fn collect(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(root, &path, out);
        } else if let Ok(bytes) = std::fs::read(&path) {
            let key = path.strip_prefix(root).unwrap().to_string_lossy().into_owned();
            out.insert(key, bytes);
        }
    }
}

// ------------------------------------------------------------------ init

#[test]
fn init_in_an_empty_directory_creates_the_store_skeleton_with_no_head() {
    let scratch = scratch("init-empty");
    let dir = scratch.root.join("fresh");
    std::fs::create_dir_all(&dir).unwrap();

    let result = napl(&dir, &["init"]);
    assert_eq!(result.exit_code, 0);
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("initialized"));
    assert_eq!(payload["created"], json!([".napl/store"]));
    assert!(dir.join(".napl/store/objects").is_dir(), "store skeleton exists");
    assert!(!dir.join(".napl/store/HEAD").exists(), "no head is written");
}

#[test]
fn init_in_an_existing_workspace_changes_nothing_and_says_so() {
    let scratch = scratch("init-existing");
    let dir = scratch.root.join("ws");
    std::fs::create_dir_all(&dir).unwrap();
    napl(&dir, &["init"]);
    let before = store_snapshot(&dir);

    let again = napl(&dir, &["init"]);
    assert_eq!(again.exit_code, 0);
    let payload: serde_json::Value = serde_json::from_slice(&again.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("already_initialized"));
    assert_eq!(payload["changed"], json!([]));
    assert_eq!(store_snapshot(&dir), before, "store bytes are untouched");
}

#[test]
fn init_never_overwrites_an_existing_store_with_commits() {
    let (scratch, ws) = two_modules("init-commits");
    let candidate = rust_candidate(&scratch, "leaf", "leaf", BASE_LIB);
    commit_ok(&scratch, &ws, "leaf", "leaf", &candidate);
    let before = store_snapshot(&ws);

    let again = napl(&ws, &["init"]);
    assert_eq!(again.exit_code, 0);
    let payload: serde_json::Value = serde_json::from_slice(&again.stdout).unwrap();
    assert_eq!(payload["outcome"], json!("already_initialized"));
    assert_eq!(store_snapshot(&ws), before, "committed store bytes are unchanged");
}

/// A bare `napl q`: the verb with nothing where its expression belongs, either
/// the end of the line or a switch taking the operand's place.
fn spells_a_bare_napl_q(line: &str) -> bool {
    const VERB: &str = "napl q";
    let mut rest = line;
    while let Some(at) = rest.find(VERB) {
        rest = &rest[at + VERB.len()..];
        let bare = match rest.chars().next() {
            None => true,
            Some(c) if c.is_whitespace() => match rest.trim_start().chars().next() {
                None => true,
                Some(first) => first == '-',
            },
            Some(_) => false,
        };
        if bare {
            return true;
        }
    }
    false
}

/// Every command the scaffolded teaching spells is a valid invocation under the
/// live command line contract: the query example carries its expression, and a
/// bare `napl q`, which is a usage error, is spelled nowhere.
#[test]
fn scaffolded_teaching_never_spells_a_bare_napl_q() {
    let scratch = scratch("init-teaching-query");
    let dir = scratch.root.join("fresh");
    std::fs::create_dir_all(&dir).unwrap();

    let result = napl(&dir, &["init"]);
    assert_eq!(result.exit_code, 0);
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    let next_steps = serde_json::to_string_pretty(&payload["nextSteps"]).unwrap();
    let doctrine = std::fs::read_to_string(dir.join("napl-agents.md")).unwrap();
    let claude = std::fs::read_to_string(dir.join("CLAUDE.md")).unwrap();
    let agents = std::fs::read_to_string(dir.join("AGENTS.md")).unwrap();

    for (label, text) in [
        ("napl-agents.md", doctrine.as_str()),
        ("CLAUDE.md", claude.as_str()),
        ("AGENTS.md", agents.as_str()),
        ("nextSteps", next_steps.as_str()),
    ] {
        for line in text.lines() {
            assert!(
                !spells_a_bare_napl_q(line),
                "{label} spells a bare napl q, which is a usage error: {line:?}"
            );
        }
    }

    assert!(
        doctrine.contains("napl q '.' --working-tree"),
        "the working-tree query example carries an expression: {doctrine}"
    );
}

// The `q` surface moved to the `query` module and is a jaq engine now, proven
// by tests/query.rs; the old `q <operation>` spellings are gone.

// ------------------------------------------------- init: the store's travel

/// A fresh git repository of this test's own, never this checkout: every case
/// below reads and writes hooks, so nothing may depend on the repository the
/// suite happens to run inside.
fn git_repo(scratch: &common::Scratch, label: &str) -> PathBuf {
    let dir = scratch.root.join(label);
    std::fs::create_dir_all(&dir).unwrap();
    gix::init(&dir).expect("a repository is creatable");
    dir
}

#[test]
fn init_inside_a_git_repository_writes_the_pre_push_hook_and_teaches_the_protection_rules() {
    let scratch = scratch("init-hook-absent");
    let dir = git_repo(&scratch, "repo");

    let result = napl(&dir, &["init"]);
    assert_eq!(result.exit_code, 0);
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();

    let hook = dir.join(".git/hooks/pre-push");
    assert!(hook.exists(), "the hook is written where none existed");
    assert_eq!(payload["storeBranch"]["hook"]["written"], json!(true));

    let body = std::fs::read_to_string(&hook).unwrap();
    assert!(
        body.contains("refs/heads/napl-store"),
        "the hook pushes the store branch: {body}"
    );
    // A pre-push hook runs before the push it guards, so "first" means exactly
    // this: the only push the hook performs is the store branch's, and a failure
    // there refuses the user's push instead of letting code land without its
    // records.
    let pushes: Vec<&str> = body.lines().filter(|line| line.contains("git push")).collect();
    assert_eq!(pushes.len(), 1, "the hook pushes exactly once: {body}");
    assert!(
        pushes[0].contains("refs/heads/napl-store"),
        "and that push is the store branch: {body}"
    );
    assert!(
        pushes[0].contains("exit 1"),
        "a failed store push refuses the user's push: {body}"
    );

    let rules = serde_json::to_string(&payload["storeBranch"]["protection"]).unwrap();
    assert!(rules.contains("no delete"), "the payload teaches no delete: {rules}");
    assert!(
        rules.contains("no force push"),
        "and no force push: {rules}"
    );
}

#[test]
fn init_leaves_an_existing_pre_push_hook_alone_and_prints_the_line_to_add() {
    let scratch = scratch("init-hook-present");
    let dir = git_repo(&scratch, "repo");
    let hook = dir.join(".git/hooks/pre-push");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    let mine = "#!/bin/sh\necho mine\n";
    std::fs::write(&hook, mine).unwrap();

    let result = napl(&dir, &["init"]);
    assert_eq!(result.exit_code, 0);
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();

    assert_eq!(
        std::fs::read_to_string(&hook).unwrap(),
        mine,
        "the user's hook bytes are unchanged"
    );
    assert_eq!(payload["storeBranch"]["hook"]["written"], json!(false));
    let line = payload["storeBranch"]["hook"]["hookLine"]
        .as_str()
        .expect("the payload prints the line to add");
    assert!(
        line.contains("refs/heads/napl-store"),
        "and the line pushes the store branch: {line}"
    );
}

#[test]
fn init_outside_a_git_repository_scaffolds_no_hook_and_teaches_no_git_rules() {
    let scratch = scratch("init-no-repo");
    let dir = scratch.root.join("fresh");
    std::fs::create_dir_all(&dir).unwrap();

    let result = napl(&dir, &["init"]);
    assert_eq!(result.exit_code, 0);
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();

    assert!(
        !dir.join(".git/hooks/pre-push").exists(),
        "no hook is written where there is no repository"
    );
    assert!(
        payload.get("storeBranch").is_none(),
        "and the payload carries no store-branch teaching"
    );
    let rendered = String::from_utf8(result.stdout.clone()).unwrap();
    assert!(
        !rendered.contains("napl-store"),
        "nothing in the payload mentions the store branch: {rendered}"
    );
}

// ----------------------------------------------------------------- watch

#[test]
fn watch_recompiles_when_a_prompt_changes_and_publishes_nothing_semantic() {
    let (_scratch, ws) = two_modules("watch-recompile");
    let before = store_snapshot(&ws);

    let (digest, output) = napl::watch::poll(&ws, "");
    assert!(output.is_some(), "the first observation recompiles");
    let value = output.unwrap();
    assert!(value.get("waves").is_some(), "the emitted value is a compile artifact");
    assert!(value.get("diagnostic").is_none());

    // A save that leaves bytes identical produces no recompile.
    let (same_digest, again) = napl::watch::poll(&ws, &digest);
    assert_eq!(same_digest, digest);
    assert!(again.is_none(), "identical bytes produce no recompile");

    // Touching the leaf prompt changes the digest and recompiles.
    napl_source(&ws, "leaf", &[], "The leaf, reworded.");
    let (moved, changed) = napl::watch::poll(&ws, &digest);
    assert_ne!(moved, digest, "the content digest moved");
    assert!(changed.is_some(), "the change recompiles");

    assert_eq!(store_snapshot(&ws), before, "watch publishes no semantic state");
}

#[test]
fn watch_survives_a_malformed_prompt_and_reports_it_instead_of_dying() {
    let (_scratch, ws) = two_modules("watch-malformed");
    // Break the leaf prompt's frontmatter.
    write(
        &ws.join("crates/leaf/leaf.napl"),
        "---\nmodule: leaf\ndeps: [\ntargets: [rust]\n---\nbroken.\n",
    );

    let (_digest, output) = napl::watch::poll(&ws, "");
    let value = output.expect("a malformed workspace still produces output");
    assert_eq!(value["watch"], json!("diagnostic"), "the failure is a diagnostic");
    assert!(value["diagnostic"].is_string(), "the diagnostic carries detail");
}
