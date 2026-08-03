//! Packfiles end to end against the real binary.
//!
//! `gc --apply` repacks, every successful commit repacks itself and says so
//! through the code door and the docs door alike, two commits in a row each
//! leave one pack and its index, and the pack the automatic path writes is the
//! pack `gc` would have written.

mod common;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{scratch, write, Scratch};
use napl_store::store_hash::{envelope_bytes, object_name, ObjectKind};
use serde_json::Value;

const BIN: &str = env!("CARGO_BIN_EXE_napl");

fn run(cwd: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(BIN)
        .current_dir(cwd)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("the napl binary runs");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn json(text: &str) -> Value {
    serde_json::from_str(text)
        .unwrap_or_else(|e| panic!("expected canonical JSON, got {text:?}: {e}"))
}

fn fresh(label: &str) -> (Scratch, PathBuf) {
    let scratch = scratch(label);
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    let (code, _, err) = run(&ws, &["init"]);
    assert_eq!(code, 0, "{err}");
    (scratch, ws)
}

fn add_and_commit(ws: &Path, module: &str) -> Value {
    let (code, out, err) = run(ws, &["add", "--module", module]);
    assert_eq!(code, 0, "add of {module} failed: {err}{out}");
    let record = json(&out)["record"].as_str().unwrap().to_string();
    let (code, out, err) = run(ws, &["commit", "--staged", &record]);
    assert_eq!(code, 0, "commit of {module} failed: {err}{out}");
    json(&out)
}

/// A workspace with one module and three commits of real history.
fn with_history(label: &str) -> (Scratch, PathBuf) {
    let (scratch, ws) = fresh(label);
    write(
        &ws.join("crates/base/base.napl"),
        "---\nmodule: base\ndeps: []\nroots: [base]\ntargets: [rust]\n---\n# base\n\nExpose a greeting.\n",
    );
    let api = ws.join("crates/base/src/api.rs");
    write(&api, "pub fn one() -> u32 { 1 }\n");
    add_and_commit(&ws, "base");
    write(&api, "pub fn one() -> u32 { 1 }\npub fn two() -> u32 { 2 }\n");
    add_and_commit(&ws, "base");
    write(
        &api,
        "pub fn one() -> u32 { 1 }\npub fn two() -> u32 { 2 }\npub fn three() -> u32 { 3 }\n",
    );
    add_and_commit(&ws, "base");
    (scratch, ws)
}

fn pack_dir(ws: &Path) -> PathBuf {
    ws.join(".napl/store/objects/pack")
}

/// Every pack the store holds, by name.
fn packs(ws: &Path) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let Ok(entries) = std::fs::read_dir(pack_dir(ws)) else {
        return names;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(stem) = name.strip_suffix(".naplpack") {
            names.push(stem.strip_prefix("pack-").unwrap().to_string());
        }
    }
    names.sort();
    names
}

fn pack_bytes(ws: &Path, name: &str) -> Vec<u8> {
    std::fs::read(pack_dir(ws).join(format!("pack-{name}.naplpack"))).expect("the pack is readable")
}

/// Every file the store's object area holds, relative to `.napl/store`.
fn store_object_files(ws: &Path) -> Vec<String> {
    let store = ws.join(".napl/store");
    let mut names: Vec<String> = Vec::new();
    let mut stack = vec![store.join("objects")];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rest = path.strip_prefix(&store).unwrap().to_string_lossy().into_owned();
                names.push(rest);
            }
        }
    }
    names.sort();
    names
}

/// Every loose object file the store holds.
fn loose(ws: &Path) -> BTreeSet<String> {
    let objects = ws.join(".napl/store/objects");
    let mut names: BTreeSet<String> = BTreeSet::new();
    let Ok(shards) = std::fs::read_dir(&objects) else {
        return names;
    };
    for shard in shards.flatten() {
        let prefix = shard.file_name().to_string_lossy().into_owned();
        if prefix.len() != 2 {
            continue;
        }
        for entry in std::fs::read_dir(shard.path()).unwrap().flatten() {
            names.insert(format!("{prefix}{}", entry.file_name().to_string_lossy()));
        }
    }
    names
}

/// Write `count` loose blob objects straight into the store, standing in for
/// the window between a publication and the commit that lands it. They are
/// unreachable by construction: nothing names them, which is exactly what makes
/// them litter.
fn seed_loose(ws: &Path, count: usize) {
    let objects = ws.join(".napl/store/objects");
    for index in 0..count {
        let payload = format!("loose filler {index}\n");
        let name = object_name(ObjectKind::Blob, payload.as_bytes());
        let dir = objects.join(&name[..2]);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(&name[2..]),
            envelope_bytes(ObjectKind::Blob, payload.as_bytes()),
        )
        .unwrap();
    }
}

/// What every read-only command answers, as one comparable blob.
fn answers(ws: &Path) -> Vec<(String, String)> {
    let commands: [&[&str]; 4] = [
        &["status"],
        &["blame", "crates/base/src/api.rs"],
        &["log"],
        &["q", ".modules"],
    ];
    commands
        .iter()
        .map(|args| {
            let (code, out, err) = run(ws, args);
            assert_eq!(code, 0, "{args:?} failed: {err}{out}");
            (args.join(" "), out)
        })
        .collect()
}

#[test]
fn gc_apply_repacks_the_reachable_closure_into_one_pack_and_the_store_still_answers() {
    let (_scratch, ws) = with_history("gc-repack");
    seed_loose(&ws, 4);
    let before = answers(&ws);
    assert!(!loose(&ws).is_empty(), "the store starts out loose");

    let (code, out, err) = run(&ws, &["gc", "--apply"]);
    assert_eq!(code, 0, "{err}{out}");
    let report = json(&out);
    assert!(report["repack"]["pack"].is_string(), "the payload names the pack: {out}");
    assert!(
        report["repack"]["objectsPacked"].as_u64().unwrap() > 0,
        "and the objects it packed"
    );
    assert!(
        report["repack"]["filesRemoved"].as_u64().unwrap() > 0,
        "and the files it removed"
    );
    assert_eq!(report["repack"]["applied"], Value::Bool(true));

    assert_eq!(packs(&ws).len(), 1, "one pack holds the world");
    assert_eq!(loose(&ws).len(), 0, "no reachable object is left loose");
    assert_eq!(answers(&ws), before, "every command answers identically");

    let (code, report, err) = run(&ws, &["fsck"]);
    assert_eq!(code, 0, "the store is healthy after the repack: {err}{report}");
    assert_eq!(json(&report)["findings"].as_array().unwrap().len(), 0);
}

#[test]
fn the_dry_gc_reports_what_a_repack_would_write_without_writing_it() {
    let (_scratch, ws) = with_history("gc-dry");
    seed_loose(&ws, 4);
    let loose_before = loose(&ws);
    let packs_before = packs(&ws);
    let (code, out, err) = run(&ws, &["gc"]);
    assert_eq!(code, 0, "{err}{out}");
    let planned = json(&out)["repack"].clone();
    assert!(planned["pack"].is_string(), "the dry run names the pack it would write");
    assert_eq!(planned["applied"], Value::Bool(false));
    assert_eq!(loose(&ws), loose_before, "and writes nothing");
    assert_eq!(packs(&ws), packs_before, "and packs nothing");

    let (code, out, err) = run(&ws, &["gc", "--apply"]);
    assert_eq!(code, 0, "{err}{out}");
    assert_eq!(
        json(&out)["repack"]["pack"], planned["pack"],
        "the applied repack writes exactly the pack the dry run named"
    );
}

#[test]
fn every_successful_commit_repacks_and_leaves_one_pack_its_index_and_no_reachable_loose() {
    let (_scratch, ws) = with_history("commit-repacks");
    write(
        &ws.join("crates/base/src/api.rs"),
        "pub fn one() -> u32 { 1 }\npub fn six() -> u32 { 6 }\n",
    );
    let payload = add_and_commit(&ws, "base");
    assert_eq!(payload["outcome"], Value::String("success".to_string()));
    let repack = payload["repack"].clone();
    assert!(repack["pack"].is_string(), "the commit says what it packed: {payload}");
    assert!(repack["objectsPacked"].as_u64().unwrap() > 0);
    assert!(
        repack["swept"].is_u64(),
        "and says what it swept beside it, because the repack subsumes the sweep: {payload}"
    );

    let pack = repack["pack"].as_str().unwrap().to_string();
    assert_eq!(packs(&ws), vec![pack.clone()], "one pack holds the world");
    assert_eq!(loose(&ws).len(), 0, "and nothing reachable is left loose");
    assert_eq!(
        store_object_files(&ws),
        vec![
            format!("objects/pack/pack-{pack}.idx"),
            format!("objects/pack/pack-{pack}.naplpack"),
        ],
        "the store a reader sees is the pack and its index"
    );
    assert!(ws.join(".napl/store/HEAD").is_file(), "beside HEAD");

    let (code, report, err) = run(&ws, &["fsck"]);
    assert_eq!(code, 0, "{err}{report}");
    assert_eq!(json(&report)["findings"].as_array().unwrap().len(), 0);
}

#[test]
fn a_docs_only_commit_repacks_and_leaves_one_pack_its_index_and_head() {
    let (_scratch, ws) = with_history("docs-commit-repacks");
    write(
        &ws.join("crates/base/base.napl"),
        "---\nmodule: base\ndeps: []\nroots: [base]\ntargets: [rust]\n---\n# base\n\nExpose a greeting.\n\n::: docs\nDisplay prose nobody hashes.\n:::\n",
    );

    let (code, out, err) = run(&ws, &["add", "crates/base/base.napl"]);
    assert_eq!(code, 0, "staging the docs edit failed: {err}{out}");
    let staged = json(&out);
    assert_eq!(staged["records"][0]["kind"], Value::String("docs".to_string()), "{staged}");
    let record = staged["record"].as_str().expect("a single record is named").to_string();

    let (code, out, err) = run(&ws, &["commit", "--staged", &record]);
    assert_eq!(code, 0, "the docs commit failed: {err}{out}");
    let payload = json(&out);
    assert_eq!(payload["outcome"], Value::String("success".to_string()), "{payload}");
    assert_eq!(payload["kind"], Value::String("docs-only".to_string()), "{payload}");

    let repack = payload["repack"].clone();
    assert!(
        repack["pack"].is_string(),
        "the docs door packs through the same seam a code commit does: {payload}"
    );
    let pack = repack["pack"].as_str().unwrap().to_string();
    assert_eq!(packs(&ws), vec![pack.clone()], "one pack holds the world");
    assert_eq!(loose(&ws).len(), 0, "and nothing is left loose");
    assert_eq!(
        store_object_files(&ws),
        vec![
            format!("objects/pack/pack-{pack}.idx"),
            format!("objects/pack/pack-{pack}.naplpack"),
        ],
        "the store a reader sees is the pack and its index"
    );
    assert!(ws.join(".napl/store/HEAD").is_file(), "beside HEAD");

    let (code, report, err) = run(&ws, &["fsck"]);
    assert_eq!(code, 0, "{err}{report}");
    assert_eq!(json(&report)["findings"].as_array().unwrap().len(), 0);
}

#[test]
fn two_commits_in_a_row_each_land_the_whole_closure_in_one_pack_and_the_store_answers_identically()
{
    let (_scratch, ws) = with_history("two-commits");
    let bodies = [
        "pub fn one() -> u32 { 1 }\npub fn nine() -> u32 { 9 }\n",
        "pub fn one() -> u32 { 1 }\npub fn ten() -> u32 { 10 }\n",
    ];
    for body in bodies {
        write(&ws.join("crates/base/src/api.rs"), body);
        let payload = add_and_commit(&ws, "base");
        assert_eq!(payload["outcome"], Value::String("success".to_string()));
        let pack = payload["repack"]["pack"]
            .as_str()
            .unwrap_or_else(|| panic!("this commit repacked: {payload}"))
            .to_string();
        assert_eq!(packs(&ws), vec![pack.clone()], "one pack after every commit");
        assert_eq!(loose(&ws).len(), 0, "and no reachable object left loose");

        let before = answers(&ws);
        let (code, out, err) = run(&ws, &["gc", "--apply"]);
        assert_eq!(code, 0, "{err}{out}");
        assert_eq!(
            json(&out)["repack"]["pack"].as_str().unwrap(),
            pack,
            "the commit already wrote the pack gc would write"
        );
        assert_eq!(answers(&ws), before, "every command answers identically");

        let (code, report, err) = run(&ws, &["fsck"]);
        assert_eq!(code, 0, "{err}{report}");
        assert_eq!(json(&report)["findings"].as_array().unwrap().len(), 0);
    }
}

#[test]
fn the_automatic_repack_writes_the_byte_identical_pack_gc_would_have_written() {
    let (_auto_scratch, auto) = with_history("auto-pack");
    let (_gc_scratch, explicit) = with_history("gc-pack");
    let last = "pub fn one() -> u32 { 1 }\npub fn seven() -> u32 { 7 }\n";

    write(&auto.join("crates/base/src/api.rs"), last);
    let payload = add_and_commit(&auto, "base");
    let auto_pack = payload["repack"]["pack"].as_str().expect("the commit repacked").to_string();

    write(&explicit.join("crates/base/src/api.rs"), last);
    add_and_commit(&explicit, "base");
    let (code, out, err) = run(&explicit, &["gc", "--apply"]);
    assert_eq!(code, 0, "{err}{out}");
    let gc_pack = json(&out)["repack"]["pack"].as_str().unwrap().to_string();

    assert_eq!(auto_pack, gc_pack, "the two packs carry the same self-address");
    assert_eq!(
        pack_bytes(&auto, &auto_pack),
        pack_bytes(&explicit, &gc_pack),
        "and the same bytes"
    );
}

#[test]
fn a_removal_repacks_through_the_same_seam() {
    let (_scratch, ws) = with_history("removal-repacks");
    write(
        &ws.join("crates/spare/spare.napl"),
        "---\nmodule: spare\ndeps: []\ntargets: [rust]\n---\n# spare\n\nA module with nothing depending on it.\n",
    );
    write(&ws.join("crates/spare/src/api.rs"), "pub fn spare() -> u32 { 0 }\n");
    add_and_commit(&ws, "spare");

    let (code, out, err) = run(&ws, &["remove", "spare"]);
    assert_eq!(code, 0, "{err}{out}");
    let payload = json(&out);
    let repack = payload["repack"].clone();
    assert!(
        repack["pack"].is_string(),
        "a removal packs through the same seam a commit does: {payload}"
    );
    assert_eq!(packs(&ws).len(), 1, "and leaves one pack");
    assert_eq!(loose(&ws).len(), 0, "and nothing is left loose");

    let (code, report, err) = run(&ws, &["fsck"]);
    assert_eq!(code, 0, "{err}{report}");
    assert_eq!(json(&report)["findings"].as_array().unwrap().len(), 0);
}

/// A pid that certainly names no live process: a child run to completion.
fn a_dead_pid() -> u64 {
    let mut child = Command::new("/bin/sh")
        .args(["-c", "exit 0"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("a shell runs");
    let pid = u64::from(child.id());
    child.wait().expect("and exits");
    pid
}

/// Write the objects lock by hand, as a holder with the given pid would have.
fn plant_objects_lock(ws: &Path, pid: u64) {
    let locks = ws.join(".napl/store/locks");
    std::fs::create_dir_all(&locks).unwrap();
    write(
        &locks.join("objects.lock"),
        &format!(
            "{{\"host\":\"\",\"pid\":{pid},\"purpose\":\"objects\",\"startTime\":0,\"token\":\"planted\"}}\n"
        ),
    );
}

#[test]
fn the_objects_lock_excludes_a_second_repack() {
    let (_scratch, ws) = with_history("objects-lock-excludes");
    plant_objects_lock(&ws, u64::from(std::process::id()));

    let (code, out, err) = run(&ws, &["gc", "--apply"]);
    assert_ne!(
        code, 0,
        "a live holder means two repacks would rewrite the layout at once: {err}{out}"
    );
    assert_eq!(json(&out)["outcome"], Value::String("lock-contended".to_string()));
}

#[test]
fn an_abandoned_objects_lock_is_stolen_rather_than_wedging() {
    let (_scratch, ws) = with_history("objects-lock-stolen");
    plant_objects_lock(&ws, a_dead_pid());

    let (code, out, err) = run(&ws, &["gc", "--apply"]);
    assert_eq!(
        code, 0,
        "the lock holds no invariant a crashed holder could corrupt: {err}{out}"
    );
    assert!(json(&out)["repack"]["pack"].is_string(), "and the repack ran: {out}");

    let (code, report, err) = run(&ws, &["fsck"]);
    assert_eq!(code, 0, "{err}{report}");
    assert_eq!(json(&report)["findings"].as_array().unwrap().len(), 0);
}

#[test]
fn a_commit_that_cannot_repack_says_so_rather_than_going_quiet() {
    let (_scratch, ws) = with_history("repack-skipped");
    plant_objects_lock(&ws, u64::from(std::process::id()));

    write(
        &ws.join("crates/base/src/api.rs"),
        "pub fn one() -> u32 { 1 }\npub fn eight() -> u32 { 8 }\n",
    );
    let payload = add_and_commit(&ws, "base");
    assert_eq!(payload["outcome"], Value::String("success".to_string()));
    assert!(
        payload.get("repack").is_none(),
        "the repack did not run: {payload}"
    );
    assert_eq!(
        payload["repackSkipped"],
        Value::String("lock-contended".to_string()),
        "and the payload says why rather than going quiet: {payload}"
    );
    assert!(!loose(&ws).is_empty(), "the store really is still loose");
}
