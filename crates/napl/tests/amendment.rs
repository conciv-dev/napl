//! The wave-5 amendment, end to end against the real binary.
//!
//! Every case here drives the shipped executable, because every one of these
//! contracts is about what a caller reads on stdout, stderr, and the exit code:
//! a sweep that leaves a store healthy, a plan that labels a projection, a dry
//! run that says what it did not judge, a refusal that reports both endpoints, a
//! bare commit that lands a shared crate by itself.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{read, scratch, write, Scratch};
use serde_json::Value;

const BIN: &str = env!("CARGO_BIN_EXE_napl");

/// Run the real binary inside a directory and capture everything it said.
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

/// A workspace with `.napl` and nothing else.
fn fresh(label: &str) -> (Scratch, PathBuf) {
    let scratch = scratch(label);
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    let (code, _, err) = run(&ws, &["init"]);
    assert_eq!(code, 0, "{err}");
    (scratch, ws)
}

/// Stage a module's whole owned tree and install it, asserting both succeed.
fn add_and_commit(ws: &Path, module: &str) {
    let (code, out, err) = run(ws, &["add", "--module", module]);
    assert_eq!(code, 0, "add of {module} failed: {err}{out}");
    let record = json(&out)["record"].as_str().unwrap().to_string();
    let (code, out, err) = run(ws, &["commit", "--staged", &record]);
    assert_eq!(code, 0, "commit of {module} failed: {err}{out}");
}

// ------------------------------------------------------------ 1. transitive gc

/// The store-integrity fix. A sweep over a workspace that has real history has
/// to keep every object every historical state reaches, not just the objects the
/// current head names: an output tree two commits back is reachable through the
/// event chain, and sweeping it leaves a store that fails its own integrity pass
/// and a `blame` that cannot replay.
#[test]
fn gc_apply_on_a_workspace_with_history_leaves_fsck_healthy_and_blame_replaying() {
    let (_scratch, ws) = fresh("gc-history");
    write(
        &ws.join("crates/base/base.napl"),
        "---\nmodule: base\ndeps: []\nroots: [base]\ntargets: [rust]\n---\n# base\n\nExpose a greeting.\n",
    );
    let api = ws.join("crates/base/src/api.rs");

    // Three commits, so the head's ancestry holds two superseded output trees
    // and every blob under them.
    write(&api, "pub fn one() -> u32 { 1 }\n");
    add_and_commit(&ws, "base");
    write(&api, "pub fn one() -> u32 { 1 }\npub fn two() -> u32 { 2 }\n");
    add_and_commit(&ws, "base");
    write(
        &api,
        "pub fn one() -> u32 { 1 }\npub fn two() -> u32 { 2 }\npub fn three() -> u32 { 3 }\n",
    );
    add_and_commit(&ws, "base");

    let head_before = json(&run(&ws, &["status"]).1)["head"].as_str().unwrap().to_string();
    assert_eq!(run(&ws, &["fsck"]).0, 0, "the store is healthy before the sweep");
    let (code, before, err) = run(&ws, &["blame", "crates/base/src/api.rs"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        json(&before)["lines"].as_array().unwrap().len(),
        3,
        "blame replays every line before the sweep"
    );

    let (code, out, err) = run(&ws, &["gc", "--apply"]);
    assert_eq!(code, 0, "{err}{out}");

    // Healthy before implies healthy after. This is the whole law.
    let (code, report, err) = run(&ws, &["fsck"]);
    assert_eq!(code, 0, "the store is still healthy after the sweep: {err}{report}");
    assert_eq!(json(&report)["findings"].as_array().unwrap().len(), 0);

    let (code, after, err) = run(&ws, &["blame", "crates/base/src/api.rs"]);
    assert_eq!(code, 0, "blame still replays after the sweep: {err}{after}");
    assert_eq!(after, before, "the same ancestry, byte for byte");

    assert_eq!(
        json(&run(&ws, &["status"]).1)["head"].as_str().unwrap(),
        head_before,
        "the head is intact"
    );
}

/// A sweep still sweeps. Keeping history reachable is not the same as keeping
/// everything, and an object nothing reaches is still litter.
#[test]
fn gc_still_sweeps_an_object_no_head_reaches() {
    let (_scratch, ws) = fresh("gc-sweeps");
    write(
        &ws.join("crates/base/base.napl"),
        "---\nmodule: base\ndeps: []\ntargets: [rust]\n---\n# base\n\nProse.\n",
    );
    write(&ws.join("crates/base/src/api.rs"), "pub fn one() -> u32 { 1 }\n");
    add_and_commit(&ws, "base");

    // Staging a candidate nobody commits ingests blobs no head will ever reach.
    let orphan = ws.join("crates/base/src/api.rs");
    write(&orphan, "pub fn one() -> u32 { 111 }\n");
    let (code, _, err) = run(&ws, &["add", "--module", "base"]);
    assert_eq!(code, 0, "{err}");

    let (code, out, err) = run(&ws, &["gc"]);
    assert_eq!(code, 0, "{err}{out}");
    assert!(
        !json(&out)["swept"].as_array().unwrap().is_empty(),
        "the plan sweeps what no head reaches: {out}"
    );
}

// -------------------------------------------------------- 2. projection teaching

/// The plan labels every projection path for what it is and names one concrete
/// legal first output, so the obvious wrong first move is warned against before
/// it is made rather than rejected after.
#[test]
fn the_plan_labels_projections_and_names_a_legal_first_output() {
    let (_scratch, ws) = fresh("plan-projection");
    write(
        &ws.join("crates/gamma/gamma.napl"),
        "---\nmodule: gamma\ndeps: []\ntargets: [rust]\n---\n# gamma\n\nProse.\n",
    );

    let (code, out, err) = run(&ws, &["status", "--module", "gamma"]);
    assert_eq!(code, 0, "{err}{out}");
    let plan = &json(&out)["plan"];

    let projections = plan["projections"].as_array().expect("the plan labels projections");
    assert!(!projections.is_empty(), "the rust target has a projection: {out}");
    for projection in projections {
        assert_eq!(projection["ownership"], "tool-derived");
        assert_eq!(projection["userSupplied"], false);
        assert!(
            projection["owner"].as_str().unwrap().contains("no module"),
            "every projection names its owner: {projection}"
        );
    }
    assert_eq!(
        plan["projection"]["ownership"], "tool-derived",
        "the derived entry file the payload carries is labeled too"
    );

    assert_eq!(
        plan["firstOutput"]["path"], "crates/gamma/src/gamma.rs",
        "the plan names one concrete legal first output: {out}"
    );
}

/// The add refusal for a module owning nothing stageable says the same thing:
/// which present paths are projections, and what the first legal file would be.
#[test]
fn the_add_refusal_for_an_empty_module_names_projections_and_the_first_legal_file() {
    let (_scratch, ws) = fresh("empty-module");
    write(
        &ws.join("crates/gamma/gamma.napl"),
        "---\nmodule: gamma\ndeps: []\ntargets: [rust]\n---\n# gamma\n\nProse.\n",
    );
    // The one file present is the crate entry file, which is a projection this
    // module may not own. "Owns nothing" while a file plainly sits there has to
    // explain itself.
    write(&ws.join("crates/gamma/src/lib.rs"), "pub mod gamma;\n");

    let (code, out, err) = run(&ws, &["add", "--module", "gamma"]);
    assert_ne!(code, 0, "a module with nothing stageable refuses: {out}{err}");
    let payload = json(&out);
    assert_eq!(payload["outcome"], "invalid-candidate");

    let present = payload["projectionsPresent"]
        .as_array()
        .expect("the refusal names which present paths are projections");
    assert_eq!(present.len(), 1, "{out}");
    assert_eq!(present[0]["path"], "crates/gamma/src/lib.rs");
    assert_eq!(present[0]["ownership"], "tool-derived");
    assert_eq!(
        payload["firstOutput"]["path"], "crates/gamma/src/gamma.rs",
        "the refusal names what the first legal file would be: {out}"
    );
}

// ------------------------------------------------------- 3. the --check verdict

/// `would-stage` is a verdict about a record, never about code. The dry run
/// enumerates the validations that ran and names target-language validity as the
/// one it deliberately did not judge.
#[test]
fn add_check_enumerates_what_it_judged_and_names_code_validity_as_not_judged() {
    let (_scratch, ws) = committed_alpha("check-verdict");

    // A syntactically invalid file, owned and staged, which the dry run has no
    // business judging.
    write(
        &ws.join("crates/alpha/src/broken.rs"),
        "pub fn ( this is not rust at all {{{\n",
    );

    // Under the parse gate the dry run refuses this file rather than answering
    // would-stage over it: a surface extracted from a broken tree is not a fact
    // worth recording, so syntax is judged and named among the validations.
    let (code, out, err) = run(&ws, &["add", "--module", "alpha", "--check"]);
    assert_eq!(code, 20, "an unparseable staged file refuses: {err}{out}");
    let payload = json(&out);
    assert_eq!(payload["outcome"], "invalid-candidate");
    assert_eq!(payload["semanticStatePublished"], false);

    let ran: Vec<&str> = payload["validations"]
        .as_array()
        .expect("the verdict enumerates the validations that ran")
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    for expected in [
        "placement",
        "ingest",
        "parse gate",
        "attribution transport",
        "evidence",
    ] {
        assert!(ran.contains(&expected), "{expected} is enumerated: {out}");
    }
    for entry in payload["validations"].as_array().unwrap() {
        assert_eq!(entry["judged"], true);
    }

    // The refusal names the file and the first error's line, so nobody bisects.
    assert_eq!(
        payload["parseFailure"]["file"],
        "crates/alpha/src/broken.rs"
    );
    assert!(payload["parseFailure"]["line"].as_u64().unwrap() >= 1);
    assert!(payload["detail"]
        .as_str()
        .unwrap()
        .contains("crates/alpha/src/broken.rs"));

    // And what stays unjudged is everything past syntax, never syntax itself.
    let not_judged = payload["notJudged"]
        .as_array()
        .expect("the verdict names what it did not judge");
    assert_eq!(not_judged.len(), 1, "{out}");
    assert_eq!(not_judged[0]["name"], "everything past syntax");
    assert_eq!(not_judged[0]["judged"], false);
    assert!(
        not_judged[0]["detail"]
            .as_str()
            .unwrap()
            .contains("acceptance battery"),
        "it names whose job that is: {out}"
    );

    // And it wrote nothing.
    assert!(
        !ws.join(".napl/staging").exists()
            || std::fs::read_dir(ws.join(".napl/staging")).unwrap().count() == 0,
        "the dry run stages no record"
    );

    // With the broken file gone the same dry run answers would-stage, and the
    // parse gate is still enumerated as a validation that ran.
    std::fs::remove_file(ws.join("crates/alpha/src/broken.rs")).unwrap();
    let (code, out, err) = run(&ws, &["add", "--module", "alpha", "--check"]);
    assert_eq!(code, 0, "a clean tree answers: {err}{out}");
    let payload = json(&out);
    assert_eq!(payload["outcome"], "would-stage");
    assert_eq!(payload["staged"], false);
    let ran: Vec<&str> = payload["validations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect();
    assert!(ran.contains(&"parse gate"), "{out}");
}

// ------------------------------------------------ 4. per-side transport verdicts

/// A reference has two ends and they are diffed against different content. A
/// refusal reports both verdicts: the side that transported serves its
/// transported range, and only the side that actually needs a human is asked
/// for.
#[test]
fn a_per_side_transport_refusal_serves_the_surviving_sides_transported_range() {
    let (_scratch, ws) = committed_alpha("per-side");

    // Rewrite only the first prompt block. The code never moves.
    write(
        &ws.join("crates/alpha/alpha.napl"),
        "---\nmodule: alpha\ndeps: []\ntargets: [rust]\n---\n# alpha rewritten\n\nA completely different sentence.\n\n## details\n\nMore prose about alpha.\n",
    );

    let (code, out, err) = run(&ws, &["add", "--module", "alpha", "--check"]);
    assert_ne!(code, 0, "an unproven claim refuses: {out}{err}");
    let payload = json(&out);
    assert_eq!(payload["outcome"], "invalid-candidate");

    let listed = payload["listedClaims"].as_array().unwrap();
    assert_eq!(listed.len(), 1, "only the rewritten block's claim is listed: {out}");
    let claim = &listed[0];

    assert_eq!(claim["endpoints"]["prompt"]["verdict"], "refused");
    assert_eq!(
        claim["endpoints"]["code"]["verdict"], "transported",
        "the code side never moved, so it transported: {out}"
    );
    assert!(
        !claim["endpoints"]["code"]["transported"].is_null(),
        "the transported code range is served beside the failed prompt range: {out}"
    );
    assert_eq!(
        claim["affirmationNeeded"],
        serde_json::json!(["prompt"]),
        "only the side that needs a human is asked for: {out}"
    );
}

// ---------------------------------------------------- 5. the map contract

/// A bad `--attribution` file is answered like a bad ref payload: the whole
/// contract at once, every field and one complete valid example, never a bare
/// "not parseable".
#[test]
fn a_bad_attribution_file_answers_with_the_complete_map_contract() {
    let (scratch, ws) = committed_alpha("map-contract");
    let bad = scratch.root.join("bad-map.yaml");
    write(&bad, "{}\n");

    let (code, out, err) = run(
        &ws,
        &["add", "--module", "alpha", "--attribution", bad.to_str().unwrap()],
    );
    assert_ne!(code, 0, "a bad map refuses: {out}{err}");
    let contract = &json(&out)["mapContract"];
    assert!(!contract.is_null(), "the refusal carries the map contract: {out}");

    let fields: Vec<&str> = contract["fields"]
        .as_array()
        .expect("the contract lists every field")
        .iter()
        .map(|field| field["name"].as_str().unwrap())
        .collect();
    for expected in [
        "module",
        "target",
        "stale",
        "entries",
        "entries[].promptLines",
        "entries[].file",
        "entries[].lines",
        "entries[].law",
        "entries[].note",
        "entries[].direction",
        "entries[].provenance",
    ] {
        assert!(fields.contains(&expected), "{expected} is named: {out}");
    }
    assert_eq!(contract["flag"], "--attribution");
    assert_eq!(contract["wholeToken"], "whole");

    // The example is complete: it is a map, and it stages.
    let example = contract["example"].as_str().expect("one complete valid example");
    assert!(example.contains("entries:"), "{example}");
    assert!(example.contains("promptLines"), "{example}");
    assert!(example.contains("law: true"), "{example}");
    assert!(example.contains("whole"), "{example}");
}

// -------------------------------------------- 6. bare commit lands a shared crate

/// Two modules sharing one crate overlap on the crate's ownership write key, so
/// the second always arrives against a head the first just moved. Bare commit
/// re-derives it and retries once, which is what makes the pair one invocation
/// instead of a hand-ordered sequence.
#[test]
fn bare_commit_re_derives_and_lands_two_modules_sharing_one_crate() {
    let (scratch, ws) = fresh("shared-crate");
    for module in ["first", "second"] {
        write(
            &ws.join(format!("crates/shared/{module}.napl")),
            &format!("---\nmodule: {module}\ndeps: []\ntargets: [rust]\n---\n# {module}\n\nProse.\n"),
        );
    }
    // Their globs are identical, so the cold start declares each one's bytes.
    for module in ["first", "second"] {
        let candidate = scratch.root.join(format!("candidate-{module}"));
        write(
            &candidate.join(format!("crates/shared/src/{module}.rs")),
            &format!("pub fn {module}() -> u32 {{ 1 }}\n"),
        );
        let (code, out, err) = run(
            &ws,
            &["add", candidate.to_str().unwrap(), "--module", module],
        );
        assert_eq!(code, 0, "add of {module} failed: {err}{out}");
    }

    let (code, out, err) = run(&ws, &["commit"]);
    assert_eq!(code, 0, "both land in one invocation: {err}{out}");
    let payload = json(&out);
    let outcomes = payload["outcomes"].as_array().unwrap();
    assert_eq!(outcomes.len(), 2);
    for outcome in outcomes {
        assert_eq!(outcome["outcome"], "success", "{out}");
    }
    assert_eq!(
        outcomes.iter().filter(|o| o["retried"] == true).count(),
        1,
        "exactly one record was re-derived against the head the other moved: {out}"
    );
}

/// Commit sweeps the record it installed, so a later bare commit never
/// re-attempts history.
#[test]
fn commit_sweeps_the_record_it_installed_so_a_second_bare_commit_does_nothing() {
    let (_scratch, ws) = fresh("sweep-on-success");
    write(
        &ws.join("crates/base/base.napl"),
        "---\nmodule: base\ndeps: []\ntargets: [rust]\n---\n# base\n\nProse.\n",
    );
    write(&ws.join("crates/base/src/api.rs"), "pub fn one() -> u32 { 1 }\n");

    let (code, out, err) = run(&ws, &["add", "--module", "base"]);
    assert_eq!(code, 0, "{err}{out}");

    let (code, out, err) = run(&ws, &["commit"]);
    assert_eq!(code, 0, "{err}{out}");
    assert_eq!(json(&out)["outcomes"][0]["outcome"], "success");

    let staged = std::fs::read_dir(ws.join(".napl/staging"))
        .map(|entries| entries.count())
        .unwrap_or(0);
    assert_eq!(staged, 0, "the installed record was swept");

    let (code, out, err) = run(&ws, &["commit"]);
    assert_eq!(code, 0, "{err}{out}");
    assert_eq!(
        json(&out)["outcomes"].as_array().unwrap().len(),
        0,
        "a second bare commit re-attempts no history: {out}"
    );
}

// --------------------------------------------------- 7. the edit success payload

/// A recorded edit serves its reference verbatim, names the transition, and says
/// plainly that the edited file is still working-tree drift; `show` lists the
/// transition's references inline exactly as it lists notes.
#[test]
fn a_recorded_edit_serves_its_reference_verbatim_and_show_lists_it() {
    let (_scratch, ws) = committed_alpha("edit-payload");

    let reference = serde_json::json!({
        "direction": "code_to_prompt",
        "file": "crates/alpha/src/api.rs",
        "lines": [1, 3],
        "module": "alpha",
        "note": "the reference this edit records",
        "promptLines": [1, 3],
    })
    .to_string();

    let (code, out, err) = run(
        &ws,
        &[
            "edit",
            "crates/alpha/src/api.rs",
            "--old-string",
            "// tail",
            "--new-string",
            "// tail touched",
            "--ref",
            &reference,
        ],
    );
    assert_eq!(code, 0, "the edit records and commits in one call: {err}{out}");
    let payload = json(&out);
    assert_eq!(payload["recorded"], true);
    assert_eq!(payload["outputTreeChanged"], false);

    let recorded = &payload["reference"];
    assert!(!recorded.is_null(), "the payload carries the reference: {out}");
    assert_eq!(recorded["direction"], "code_to_prompt");
    assert_eq!(recorded["file"], "crates/alpha/src/api.rs");
    assert_eq!(recorded["note"], "the reference this edit records");
    assert_eq!(recorded["lines"], serde_json::json!([1, 3]));
    assert_eq!(recorded["promptLines"], serde_json::json!([1, 3]));

    assert_eq!(payload["editedPathState"], "working-tree drift");
    assert!(
        payload["driftUntil"]
            .as_str()
            .unwrap()
            .contains("working-tree drift"),
        "the payload says the file is still drift until its module commits: {out}"
    );

    let transition = payload["transition"].as_str().expect("the transition hash");
    let (code, shown, err) = run(&ws, &["show", transition]);
    assert_eq!(code, 0, "{err}{shown}");
    let listed = json(&shown)["references"]
        .as_array()
        .expect("show lists the transition's references inline")
        .clone();
    assert_eq!(listed.len(), 1, "{shown}");
    assert_eq!(listed[0]["note"], "the reference this edit records");
}

// ------------------------------------------------------------- 8. diff's operand

/// Diff's operand is a target name and its usage line spells it. An operand that
/// is not one teaches the vocabulary instead of failing obscurely.
#[test]
fn diff_refuses_a_non_target_operand_naming_the_target_names_that_exist() {
    let (_scratch, ws) = committed_alpha("diff-operand");

    let (code, out, err) = run(&ws, &["diff", "alpha"]);
    assert_eq!(code, 2, "a module name is a usage error: {out}{err}");
    let payload = json(&err);
    assert_eq!(payload["outcome"], "usage");
    let detail = payload["detail"].as_str().unwrap();
    assert!(detail.contains("rust"), "it names the targets that exist: {err}");
    assert!(detail.contains("typescript"), "{err}");
    assert_eq!(
        payload["usage"], "napl diff <target-name>",
        "the usage line spells the operand: {err}"
    );

    // A file path is refused the same way, and the real target still works.
    assert_eq!(run(&ws, &["diff", "crates/alpha/src/api.rs"]).0, 2);
    assert_eq!(run(&ws, &["diff", "rust"]).0, 0);
}

// ------------------------------------------------------------ 9. raw output

/// `-r` emits one newline between results and one at the end, never doubled when
/// the string itself ends in one, so a raw result diffs clean against the file it
/// came from.
#[test]
fn q_raw_output_never_doubles_a_trailing_newline() {
    let (scratch, ws) = fresh("raw-newline");
    let input = scratch.root.join("input.json");
    write(&input, "{\"a\":\"ends with newline\\n\",\"b\":\"no newline\"}\n");
    let path = input.to_str().unwrap();

    let (code, out, err) = run(&ws, &["q", ".a", path, "-r"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out, "ends with newline\n", "the string's own newline is the only one");

    let (code, out, err) = run(&ws, &["q", ".b", path, "-r"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out, "no newline\n", "a string without one gets exactly one");

    // Two results: exactly one newline between them and one at the end.
    let (code, out, err) = run(&ws, &["q", ".a,.b", path, "-r"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out, "ends with newline\nno newline\n");

    // And the round trip a pipeline actually makes: raw bytes back out equal the
    // bytes that went in.
    let file = scratch.root.join("body.json");
    let body = "line one\nline two\n";
    write(&file, &serde_json::json!({ "body": body }).to_string());
    let (code, out, _) = run(&ws, &["q", ".body", file.to_str().unwrap(), "-r"]);
    assert_eq!(code, 0);
    assert_eq!(out, body, "a raw result diffs clean against its source");
}

// ------------------------------------------------------------------- 10. init

/// The minimal prompt init teaches declares roots naming its own module, so the
/// first workspace is lint-ready; and init scaffolds the agent glue, writing only
/// what is absent and never touching an existing file.
#[test]
fn init_teaches_a_lint_ready_prompt_and_scaffolds_without_clobbering() {
    let scratch = scratch("init-scaffold");
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    // One entry file already exists and is the user's.
    write(&ws.join("CLAUDE.md"), "the user's own instructions\n");

    let (code, out, err) = run(&ws, &["init"]);
    assert_eq!(code, 0, "{err}{out}");
    let payload = json(&out);

    // The minimal prompt is lint-ready.
    let minimal = payload["nextSteps"]["minimalPrompt"].as_str().unwrap();
    assert!(
        minimal.contains("roots: [example]"),
        "the minimal prompt declares roots naming its own module: {minimal}"
    );
    let prompt_path = ws.join("example.napl");
    write(&prompt_path, minimal);
    assert_eq!(
        run(&ws, &["check", "example.napl"]).0,
        0,
        "and it still passes check"
    );
    std::fs::remove_file(&prompt_path).unwrap();

    // The scaffold: written where absent, untouched where present.
    let scaffold = payload["scaffold"].as_array().expect("init reports its scaffold");
    let entry = |path: &str| -> Value {
        scaffold
            .iter()
            .find(|entry| entry["path"] == path)
            .unwrap_or_else(|| panic!("{path} is reported: {out}"))
            .clone()
    };
    assert_eq!(entry("napl-agents.md")["written"], true);
    assert_eq!(entry("AGENTS.md")["written"], true);
    assert_eq!(entry("CLAUDE.md")["written"], false, "an existing file is untouched");
    assert!(
        !entry("CLAUDE.md")["referenceLine"].as_str().unwrap().is_empty(),
        "the payload prints the reference line the user may add by hand: {out}"
    );

    assert_eq!(
        read(&ws.join("CLAUDE.md")),
        "the user's own instructions\n",
        "the existing entry file keeps its bytes"
    );
    let doctrine = read(&ws.join("napl-agents.md"));
    assert!(doctrine.contains("Drift is legal"), "{doctrine}");
    assert!(doctrine.contains("napl add"), "{doctrine}");
    assert!(read(&ws.join("AGENTS.md")).contains("napl-agents.md"));

    // Every scaffolded file is user-owned: no later command rewrites it.
    let before = read(&ws.join("napl-agents.md"));
    write(
        &ws.join("crates/base/base.napl"),
        "---\nmodule: base\ndeps: []\ntargets: [rust]\n---\n# base\n\nProse.\n",
    );
    write(&ws.join("crates/base/src/api.rs"), "pub fn one() -> u32 { 1 }\n");
    add_and_commit(&ws, "base");
    assert_eq!(read(&ws.join("napl-agents.md")), before, "the scaffold is inert");
}

/// Init is deterministic: no environment is sniffed and no harness detected, so
/// two runs in two directories produce the same scaffold bytes.
#[test]
fn init_scaffolds_the_same_bytes_every_time() {
    let (scratch_a, ws_a) = fresh("init-det-a");
    let (_scratch_b, ws_b) = fresh("init-det-b");
    for name in ["napl-agents.md", "CLAUDE.md", "AGENTS.md"] {
        assert_eq!(
            read(&ws_a.join(name)),
            read(&ws_b.join(name)),
            "{name} is compiled in, not derived from an environment"
        );
    }
    let _ = scratch_a;
}

// ------------------------------------------------------------------ the fixture

/// One committed module with a two-block prompt and a two-entry attribution map,
/// so one block can be rewritten while the other's claim stays provable.
fn committed_alpha(label: &str) -> (Scratch, PathBuf) {
    let (scratch, ws) = fresh(label);
    write(
        &ws.join("crates/alpha/alpha.napl"),
        "---\nmodule: alpha\ndeps: []\ntargets: [rust]\n---\n# alpha\n\nAlpha exposes one function.\n\n## details\n\nMore prose about alpha.\n",
    );
    write(
        &ws.join("crates/alpha/src/api.rs"),
        "pub fn one() -> u32 {\n    1\n}\n\n// tail\n",
    );
    write(
        &ws.join("crates/alpha/src/extra.rs"),
        "pub fn two() -> u32 {\n    2\n}\n",
    );

    let map = scratch.root.join("map-alpha.yaml");
    write(
        &map,
        "module: \"alpha\"\ntarget: \"rust\"\nstale: false\nentries:\n  - promptLines:\n      - 1\n      - 3\n    file: \"crates/alpha/src/api.rs\"\n    lines:\n      - 1\n      - 3\n    note: \"the first block describes the one function\"\n  - promptLines:\n      - 5\n      - 7\n    file: \"crates/alpha/src/extra.rs\"\n    lines:\n      - 1\n      - 3\n    note: \"the details block describes the second function\"\n",
    );
    let (code, out, err) = run(
        &ws,
        &["add", "--module", "alpha", "--attribution", map.to_str().unwrap()],
    );
    assert_eq!(code, 0, "the fixture stages: {err}{out}");
    let record = json(&out)["record"].as_str().unwrap().to_string();
    let (code, out, err) = run(&ws, &["commit", "--staged", &record]);
    assert_eq!(code, 0, "the fixture commits: {err}{out}");
    (scratch, ws)
}
