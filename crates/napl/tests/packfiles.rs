//! Packfiles end to end against the real binary.
//!
//! `gc --apply` repacks, a commit after a repack keeps writing loose objects, a
//! commit that crosses the compiled-in loose bound repacks itself and says so,
//! and the pack the automatic path writes is the pack `gc` would have written.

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

/// Write `count` loose blob objects straight into the store, so a commit that
/// follows crosses the compiled-in loose bound. They are unreachable by
/// construction: nothing names them, which is exactly what makes them litter.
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
    let (code, out, err) = run(&ws, &["gc"]);
    assert_eq!(code, 0, "{err}{out}");
    let planned = json(&out)["repack"].clone();
    assert!(planned["pack"].is_string(), "the dry run names the pack it would write");
    assert_eq!(planned["applied"], Value::Bool(false));
    assert_eq!(packs(&ws).len(), 0, "and writes nothing");

    let (code, out, err) = run(&ws, &["gc", "--apply"]);
    assert_eq!(code, 0, "{err}{out}");
    assert_eq!(
        json(&out)["repack"]["pack"], planned["pack"],
        "the applied repack writes exactly the pack the dry run named"
    );
}

#[test]
fn a_commit_after_a_repack_writes_loose_objects_beside_the_pack() {
    let (_scratch, ws) = with_history("commit-after-repack");
    assert_eq!(run(&ws, &["gc", "--apply"]).0, 0);
    let pack = packs(&ws).first().cloned().expect("a pack exists");
    let before = pack_bytes(&ws, &pack);
    assert_eq!(loose(&ws).len(), 0);

    write(
        &ws.join("crates/base/src/api.rs"),
        "pub fn one() -> u32 { 1 }\npub fn two() -> u32 { 2 }\npub fn four() -> u32 { 4 }\n",
    );
    let payload = add_and_commit(&ws, "base");
    assert_eq!(payload["outcome"], Value::String("success".to_string()));
    assert!(payload.get("repack").is_none(), "no repack under the bound: {payload}");

    assert!(!loose(&ws).is_empty(), "the new objects landed loose");
    assert_eq!(packs(&ws), vec![pack.clone()], "the pack is untouched");
    assert_eq!(pack_bytes(&ws, &pack), before, "byte for byte");
    assert_eq!(run(&ws, &["fsck"]).0, 0, "a store is the sum of its packs and its loose files");
}

#[test]
fn a_commit_below_the_loose_threshold_never_repacks() {
    let (_scratch, ws) = with_history("below-threshold");
    let before = packs(&ws);
    write(
        &ws.join("crates/base/src/api.rs"),
        "pub fn one() -> u32 { 1 }\npub fn five() -> u32 { 5 }\n",
    );
    let payload = add_and_commit(&ws, "base");
    assert_eq!(payload["outcome"], Value::String("success".to_string()));
    assert!(
        payload.get("repack").is_none(),
        "a commit under the bound says nothing about packing: {payload}"
    );
    assert_eq!(packs(&ws), before, "and packs nothing");
}

#[test]
fn a_commit_crossing_the_loose_threshold_repacks_automatically_and_says_so() {
    let (_scratch, ws) = with_history("above-threshold");
    seed_loose(&ws, napl::maintenance::LOOSE_OBJECT_REPACK_THRESHOLD + 1);
    assert!(loose(&ws).len() > napl::maintenance::LOOSE_OBJECT_REPACK_THRESHOLD);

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
        repack["swept"].as_u64().unwrap()
            >= napl::maintenance::LOOSE_OBJECT_REPACK_THRESHOLD as u64,
        "and says what it swept beside it, because the repack subsumes the sweep: {payload}"
    );

    assert_eq!(packs(&ws).len(), 1, "one pack");
    assert_eq!(loose(&ws).len(), 0, "and nothing reachable left loose");
    let (code, report, err) = run(&ws, &["fsck"]);
    assert_eq!(code, 0, "{err}{report}");
    assert_eq!(json(&report)["findings"].as_array().unwrap().len(), 0);
}

#[test]
fn the_automatic_repack_writes_the_byte_identical_pack_gc_would_have_written() {
    let (_auto_scratch, auto) = with_history("auto-pack");
    let (_gc_scratch, explicit) = with_history("gc-pack");
    let last = "pub fn one() -> u32 { 1 }\npub fn seven() -> u32 { 7 }\n";

    seed_loose(&auto, napl::maintenance::LOOSE_OBJECT_REPACK_THRESHOLD + 1);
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
fn a_removal_crossing_the_loose_threshold_repacks_through_the_same_seam() {
    let (_scratch, ws) = with_history("removal-above-threshold");
    write(
        &ws.join("crates/spare/spare.napl"),
        "---\nmodule: spare\ndeps: []\ntargets: [rust]\n---\n# spare\n\nA module with nothing depending on it.\n",
    );
    write(&ws.join("crates/spare/src/api.rs"), "pub fn spare() -> u32 { 0 }\n");
    add_and_commit(&ws, "spare");

    seed_loose(&ws, napl::maintenance::LOOSE_OBJECT_REPACK_THRESHOLD + 1);
    assert!(loose(&ws).len() > napl::maintenance::LOOSE_OBJECT_REPACK_THRESHOLD);

    let (code, out, err) = run(&ws, &["remove", "spare"]);
    assert_eq!(code, 0, "{err}{out}");
    let payload = json(&out);
    let repack = payload["repack"].clone();
    assert!(
        repack["pack"].is_string(),
        "a removal crosses the same bound through the same seam: {payload}"
    );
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
    seed_loose(&ws, napl::maintenance::LOOSE_OBJECT_REPACK_THRESHOLD + 1);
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
    assert!(
        loose(&ws).len() > napl::maintenance::LOOSE_OBJECT_REPACK_THRESHOLD,
        "the store really is still loose"
    );
}
