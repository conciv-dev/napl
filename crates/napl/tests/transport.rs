//! The working-tree add forms, attribution transport, and the both-ends reads,
//! end to end against the real binary.
//!
//! These drive the shipped executable rather than the library, because the whole
//! point of the working-tree forms is what a caller types and what comes back on
//! stdout, stderr, and the exit code. A transport refusal in particular is only
//! useful if the listed claims and their observed bounds survive the process
//! boundary as canonical JSON.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

use common::{read, scratch, write, Scratch};

const BIN: &str = env!("CARGO_BIN_EXE_napl");

/// Run the real binary inside a directory and capture everything it said.
fn run(cwd: &Path, args: &[&str]) -> (i32, String, String) {
    let mut command = Command::new(BIN);
    command.current_dir(cwd);
    for arg in args {
        command.arg(arg);
    }
    let out = command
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

/// The prompt body every fixture module starts from: two heading blocks, so one
/// can be shifted while the other is rewritten.
const ALPHA_PROMPT: &str = "---\nmodule: alpha\ndeps: []\ntargets: [rust]\n---\n# alpha\n\nAlpha exposes one function.\n\n## details\n\nMore prose about alpha.\n";

const BETA_PROMPT: &str = "---\nmodule: beta\ndeps: []\ntargets: [rust]\n---\n# beta\n\nBeta exposes one function.\n";

/// Five lines, so an edit can land outside the attributed first three.
const ALPHA_API: &str = "pub fn one() -> u32 {\n    1\n}\n\n// tail\n";
const ALPHA_EXTRA: &str = "pub fn two() -> u32 {\n    2\n}\n";
const BETA_API: &str = "pub fn beta() -> u32 {\n    9\n}\n\n// tail\n";

/// The alpha map: the first heading block owns `api.rs`, the second owns
/// `extra.rs`, so a rewrite of one block leaves the other's claim provable.
const ALPHA_MAP: &str = "module: \"alpha\"\ntarget: \"rust\"\nstale: false\nentries:\n  - promptLines:\n      - 1\n      - 3\n    file: \"crates/alpha/src/api.rs\"\n    lines:\n      - 1\n      - 3\n    note: \"the first block describes the one function\"\n  - promptLines:\n      - 5\n      - 7\n    file: \"crates/alpha/src/extra.rs\"\n    lines:\n      - 1\n      - 3\n    note: \"the details block describes the second function\"\n";

const BETA_MAP: &str = "module: \"beta\"\ntarget: \"rust\"\nstale: false\nentries:\n  - promptLines:\n      - 1\n      - 3\n    file: \"crates/beta/src/api.rs\"\n    lines:\n      - 1\n      - 3\n    note: \"beta's one block describes its one function\"\n";

/// A workspace with two committed modules in two crates, each with a proven
/// attribution map, and their outputs installed in the working tree.
fn two_committed_modules(label: &str) -> (Scratch, PathBuf) {
    let scratch = scratch(label);
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    let (code, _, err) = run(&ws, &["init"]);
    assert_eq!(code, 0, "{err}");

    write(&ws.join("crates/alpha/alpha.napl"), ALPHA_PROMPT);
    write(&ws.join("crates/beta/beta.napl"), BETA_PROMPT);
    for crate_name in ["alpha", "beta"] {
        write(
            &ws.join(format!("crates/{crate_name}/Cargo.toml")),
            &format!("[package]\nname = \"{crate_name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
        );
    }

    let alpha_candidate = scratch.root.join("candidate-alpha");
    write(&alpha_candidate.join("crates/alpha/src/api.rs"), ALPHA_API);
    write(&alpha_candidate.join("crates/alpha/src/extra.rs"), ALPHA_EXTRA);
    commit_candidate(&ws, &scratch, "alpha", &alpha_candidate, ALPHA_MAP);

    let beta_candidate = scratch.root.join("candidate-beta");
    write(&beta_candidate.join("crates/beta/src/api.rs"), BETA_API);
    commit_candidate(&ws, &scratch, "beta", &beta_candidate, BETA_MAP);

    // The committed bytes are the working tree now, which is what the
    // working-tree add forms stage from.
    assert_eq!(read(&ws.join("crates/alpha/src/api.rs")), ALPHA_API);
    assert_eq!(read(&ws.join("crates/beta/src/api.rs")), BETA_API);
    (scratch, ws)
}

fn commit_candidate(ws: &Path, scratch: &Scratch, module: &str, candidate: &Path, map: &str) {
    let map_path = scratch.root.join(format!("map-{module}.yaml"));
    write(&map_path, map);
    let (code, out, err) = run(
        ws,
        &[
            "add",
            candidate.to_str().unwrap(),
            "--module",
            module,
            "--attribution",
            map_path.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 0, "add of {module} failed: {err}{out}");
    let record = json(&out)["record"].as_str().unwrap().to_string();
    let (code, out, err) = run(ws, &["commit", "--staged", &record]);
    assert_eq!(code, 0, "commit of {module} failed: {err}{out}");
}

/// The staged candidate tree of a record, as `path -> text`.
fn staged_files(ws: &Path, record: &str) -> Vec<(String, String)> {
    let dir = ws.join(record).join("candidate");
    let mut out: Vec<(String, String)> = Vec::new();
    collect_files(&dir, &dir, &mut out);
    out.sort();
    out
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_files(root, &path, out);
        } else {
            out.push((
                path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"),
                read(&path),
            ));
        }
    }
}

fn module_of<'a>(document: &'a Value, name: &str) -> &'a Value {
    document["modules"]
        .as_array()
        .expect("the document lists modules")
        .iter()
        .find(|module| module["name"] == name)
        .unwrap_or_else(|| panic!("the document has no module {name}"))
}

// ------------------------------------------------- the working-tree add forms

/// `napl add <path>` stages the owning module's committed output with exactly the
/// named file overlaid: no `--module`, and the files nobody named stay at their
/// committed bytes even when the working tree has moved on.
#[test]
fn add_of_one_working_tree_path_stages_the_committed_state_with_that_file_overlaid() {
    let (_scratch, ws) = two_committed_modules("overlay-one");
    write(
        &ws.join("crates/alpha/src/api.rs"),
        "pub fn one() -> u32 {\n    1\n}\n\n// tail edited\n",
    );
    // extra.rs also drifts, and is deliberately not named.
    write(
        &ws.join("crates/alpha/src/extra.rs"),
        "pub fn two() -> u32 {\n    22\n}\n",
    );

    let (code, out, err) = run(&ws, &["add", "crates/alpha/src/api.rs"]);
    assert_eq!(code, 0, "{err}{out}");
    let payload = json(&out);
    assert_eq!(payload["outcome"], "staged");
    assert_eq!(payload["module"], "alpha", "the path named its own module");
    assert_eq!(payload["records"].as_array().unwrap().len(), 1);

    let record = payload["record"].as_str().unwrap();
    let staged = staged_files(&ws, record);
    let names: Vec<&str> = staged.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(
        names,
        vec!["crates/alpha/src/api.rs", "crates/alpha/src/extra.rs"]
    );
    assert!(
        staged[0].1.contains("tail edited"),
        "the named file is staged from the working tree"
    );
    assert_eq!(
        staged[1].1, ALPHA_EXTRA,
        "a file nobody named stays at its committed bytes"
    );
}

/// Paths owned by two modules stage one record per module, in one invocation.
#[test]
fn paths_owned_by_two_modules_stage_one_record_per_module() {
    let (_scratch, ws) = two_committed_modules("overlay-two");
    write(
        &ws.join("crates/alpha/src/api.rs"),
        "pub fn one() -> u32 {\n    1\n}\n\n// alpha edited\n",
    );
    write(
        &ws.join("crates/beta/src/api.rs"),
        "pub fn beta() -> u32 {\n    9\n}\n\n// beta edited\n",
    );

    let (code, out, err) = run(
        &ws,
        &["add", "crates/beta/src/api.rs", "crates/alpha/src/api.rs"],
    );
    assert_eq!(code, 0, "{err}{out}");
    let payload = json(&out);
    let records = payload["records"].as_array().unwrap();
    assert_eq!(records.len(), 2);
    let modules: Vec<&str> = records
        .iter()
        .map(|record| record["module"].as_str().unwrap())
        .collect();
    assert_eq!(modules, vec!["alpha", "beta"], "one record per module, ordered");
    assert!(
        payload.get("record").is_none(),
        "a multi-module stage names no single record: {payload}"
    );

    for record in records {
        let (code, out, err) = run(
            &ws,
            &["commit", "--staged", record["record"].as_str().unwrap()],
        );
        assert_eq!(code, 0, "{err}{out}");
        assert_eq!(json(&out)["outcome"], "success");
    }
}

/// A path no module owns is a usage error that names the owned globs which do
/// exist, so the reader learns the shape of what is ownable.
#[test]
fn a_path_no_module_owns_is_a_usage_error_naming_the_owned_globs() {
    let (_scratch, ws) = two_committed_modules("unowned");
    write(&ws.join("notes.txt"), "not a module's output\n");
    let staged_before = staging_records(&ws);

    let (code, out, err) = run(&ws, &["add", "notes.txt"]);
    assert_eq!(code, 2, "the pinned usage-error code");
    assert!(out.is_empty(), "nothing on stdout: {out}");
    let payload = json(&err);
    assert_eq!(payload["outcome"], "usage");
    let detail = payload["detail"].as_str().unwrap();
    assert!(detail.contains("notes.txt"), "{detail}");
    assert!(detail.contains("crates/alpha/src/**"), "{detail}");
    assert!(detail.contains("crates/beta/src/**"), "{detail}");
    assert_eq!(
        staging_records(&ws),
        staged_before,
        "a refused add stages nothing new"
    );
}

/// The staged records a workspace currently holds, as sorted directory names.
fn staging_records(ws: &Path) -> Vec<String> {
    let mut out: Vec<String> = match std::fs::read_dir(ws.join(".napl/staging")) {
        Ok(entries) => entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect(),
        Err(_) => Vec::new(),
    };
    out.sort();
    out
}

/// Ingestion is still the first step and the only step that looks at the source,
/// so tampering with the working tree after `add` cannot change what installs.
/// The working-tree forms feed the same pipeline, so they inherit this unchanged.
#[test]
fn tampering_the_working_tree_after_a_working_tree_add_never_mixes_into_the_install() {
    let (_scratch, ws) = two_committed_modules("tamper");
    let staged_text = "pub fn one() -> u32 {\n    1\n}\n\n// staged tail\n";
    write(&ws.join("crates/alpha/src/api.rs"), staged_text);

    let (code, out, err) = run(&ws, &["add", "crates/alpha/src/api.rs"]);
    assert_eq!(code, 0, "{err}{out}");
    let record = json(&out)["record"].as_str().unwrap().to_string();

    // The working tree moves on after the bytes were ingested.
    write(
        &ws.join("crates/alpha/src/api.rs"),
        "pub fn one() -> u32 {\n    1\n}\n\n// tampered after add\n",
    );
    let (code, out, err) = run(&ws, &["commit", "--staged", &record]);
    assert_eq!(code, 0, "{err}{out}");
    assert_eq!(
        read(&ws.join("crates/alpha/src/api.rs")),
        staged_text,
        "the install came from the ingested blobs, not the tampered file"
    );
}

/// Clustering short flags into one token is outside the contract, so a clustered
/// token is simply an undeclared flag and the registry pre-pass refuses it.
#[test]
fn clustered_short_flags_are_outside_the_contract_and_refuse_as_undeclared() {
    let (_scratch, ws) = two_committed_modules("clustered");
    let (code, out, err) = run(&ws, &["q", ".", "-rh"]);
    assert_eq!(code, 2, "the pinned usage-error code: {out}{err}");
    assert!(out.is_empty(), "nothing on stdout: {out}");
    let payload = json(&err);
    assert_eq!(payload["outcome"], "usage");
    assert_eq!(payload["unknown"], "-rh");
    assert_eq!(payload["command"], "q");
}

// ------------------------------------------------------ attribution transport

/// A pure line shift transports the whole map: no `--attribution`, no counting,
/// and the recorded ranges move by exactly the delta.
#[test]
fn a_pure_line_shift_transports_the_whole_map_with_no_attribution_flag() {
    let (_scratch, ws) = two_committed_modules("pure-shift");
    // Two lines enter above everything the map points at.
    write(
        &ws.join("crates/alpha/alpha.napl"),
        &ALPHA_PROMPT.replace("---\n# alpha", "---\nA new opening paragraph.\n\n# alpha"),
    );

    let (code, out, err) = run(&ws, &["add", "--module", "alpha"]);
    assert_eq!(code, 0, "the transport needed no affirmation: {err}{out}");
    let record = json(&out)["record"].as_str().unwrap().to_string();
    let (code, out, err) = run(&ws, &["commit", "--staged", &record]);
    assert_eq!(code, 0, "{err}{out}");

    let (code, out, err) = run(&ws, &["q", ".modules[] | select(.name==\"alpha\")"]);
    assert_eq!(code, 0, "{err}");
    let alpha = json(&out);
    assert_eq!(alpha["attribution"]["status"], "fresh");
    let ranges: Vec<Vec<u64>> = alpha["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|section| {
            section["lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|line| line.as_u64().unwrap())
                .collect()
        })
        .collect();
    assert_eq!(
        ranges,
        vec![vec![3, 5], vec![7, 9]],
        "every recorded range shifted by the two inserted lines"
    );
}

/// A claim whose region was rewritten does not transport. The refusal lists
/// exactly that claim, beside the bound it was checked against, and leaves the
/// claim the diff did prove out of the listing entirely.
#[test]
fn a_claim_in_a_rewritten_region_refuses_listing_it_with_its_observed_bound() {
    let (_scratch, ws) = two_committed_modules("rewritten");
    write(
        &ws.join("crates/alpha/alpha.napl"),
        &ALPHA_PROMPT.replace("More prose about alpha.", "Something else entirely, reworded."),
    );

    let (code, out, err) = run(&ws, &["add", "--module", "alpha"]);
    assert_eq!(code, 20, "invalid-candidate: {out}{err}");
    let payload = json(&out);
    assert_eq!(payload["outcome"], "invalid-candidate");
    assert_eq!(payload["semanticStatePublished"], false);
    assert_eq!(payload["affirmationFlag"], "--attribution");
    let listed = payload["listedClaims"].as_array().unwrap();
    assert_eq!(listed.len(), 1, "only the unproven claim is listed: {payload}");
    let claim = &listed[0];
    assert_eq!(claim["promptLines"], serde_json::json!([5, 7]));
    assert_eq!(claim["file"], "crates/alpha/src/extra.rs");
    assert_eq!(claim["side"], "prompt");
    assert_eq!(claim["reason"], "region-rewritten");
    assert_eq!(
        claim["observedBound"]["lineCount"], 7,
        "the observed bound is the pending body's line count: {claim}"
    );
    assert!(
        listed
            .iter()
            .all(|claim| claim["promptLines"] != serde_json::json!([1, 3])),
        "the claim the diff proved is not listed: {payload}"
    );
}

/// Affirmations cover the listed claims only, layered over the transported
/// remainder: the carried claim keeps its transported range and the affirmed one
/// records what the author said.
#[test]
fn affirmations_layer_over_the_transported_remainder_and_stage() {
    let (scratch, ws) = two_committed_modules("affirm");
    write(
        &ws.join("crates/alpha/alpha.napl"),
        &ALPHA_PROMPT
            .replace("---\n# alpha", "---\nA new opening paragraph.\n\n# alpha")
            .replace("More prose about alpha.", "Something else entirely, reworded."),
    );
    // One entry, for the one listed claim, at its new position.
    let affirmation = scratch.root.join("affirm.yaml");
    write(
        &affirmation,
        "module: \"alpha\"\ntarget: \"rust\"\nstale: false\nentries:\n  - promptLines:\n      - 7\n      - 9\n    file: \"crates/alpha/src/extra.rs\"\n    lines:\n      - 1\n      - 3\n    note: \"re-affirmed after the details block was reworded\"\n",
    );

    let (code, out, err) = run(
        &ws,
        &[
            "add",
            "--module",
            "alpha",
            "--attribution",
            affirmation.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 0, "{err}{out}");
    let record = json(&out)["record"].as_str().unwrap().to_string();
    let (code, out, err) = run(&ws, &["commit", "--staged", &record]);
    assert_eq!(code, 0, "{err}{out}");

    let (code, out, err) = run(&ws, &["q", ".modules[] | select(.name==\"alpha\")"]);
    assert_eq!(code, 0, "{err}");
    let alpha = json(&out);
    let sections = alpha["sections"].as_array().unwrap();
    assert_eq!(sections.len(), 2, "both claims survived: {alpha}");
    assert_eq!(sections[0]["lines"], serde_json::json!([3, 5]));
    assert_eq!(
        sections[0]["note"], "the first block describes the one function",
        "the transported claim kept its recorded note"
    );
    assert_eq!(sections[1]["lines"], serde_json::json!([7, 9]));
    assert!(
        sections[1]["note"]
            .as_str()
            .unwrap()
            .contains("re-affirmed"),
        "the affirmed claim recorded what the author said: {alpha}"
    );
}

// -------------------------------------------------------- status judges both ends

/// Status reports the code side beside the prompt side: a hand edit to a
/// referenced line drifts the module and stales exactly one reference, while the
/// prompt stays fresh. Status can never read clean while the query surface reads
/// stale, because both come from one derivation.
#[test]
fn status_reports_code_side_drift_and_stale_references_beside_prompt_freshness() {
    let (_scratch, ws) = two_committed_modules("both-ends");
    let (code, out, err) = run(&ws, &["status"]);
    assert_eq!(code, 0, "{err}");
    let clean = json(&out);
    let alpha = clean["modules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|module| module["module"] == "alpha")
        .unwrap();
    assert_eq!(alpha["drift"], false);
    assert_eq!(alpha["staleReferences"], 0);

    // One referenced line of api.rs is edited by hand.
    write(
        &ws.join("crates/alpha/src/api.rs"),
        "pub fn one() -> u32 {\n    111\n}\n\n// tail\n",
    );
    let (code, out, err) = run(&ws, &["status"]);
    assert_eq!(code, 0, "{err}");
    let drifted = json(&out);
    let alpha = drifted["modules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|module| module["module"] == "alpha")
        .unwrap();
    assert_eq!(alpha["drift"], true, "the code side moved: {alpha}");
    assert_eq!(
        alpha["staleReferences"], 1,
        "only the reference into the edited file staled: {alpha}"
    );
    assert_eq!(
        alpha["attribution"]["status"], "fresh",
        "the prompt side never moved: {alpha}"
    );

    // The query surface agrees, which is the invariant that matters.
    let (code, out, err) = run(
        &ws,
        &[
            "q",
            "[.modules[] | select(.name==\"alpha\") | .sections[] | select(.referenceStatus==\"stale\")] | length",
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(out.trim(), "1", "status and q report the same staleness");
}

// -------------------------------------------------------------- query additions

/// `-r` emits string results raw, exactly as jq does, so a pipeline never needs a
/// dequoting round trip. The long spelling is the same read.
#[test]
fn q_raw_output_emits_string_contents_without_quotes() {
    let (_scratch, ws) = two_committed_modules("raw");
    let (code, out, err) = run(&ws, &["q", ".modules[0].name", "-r"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out, "alpha\n");

    let (code, long, err) = run(&ws, &["q", ".modules[0].name", "--raw-output"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(long, out, "the short and long spellings are one flag");

    let (code, quoted, err) = run(&ws, &["q", ".modules[0].name"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(quoted, "\"alpha\"\n", "without the flag it stays JSON");

    // A non-string result has no raw form to invent.
    let (code, structured, err) = run(&ws, &["q", ".modules[0].outline | length", "-r"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(structured.trim(), "2");
}

/// The document serves the prompt body's headings in order, with body-normalized
/// 1-based lines, so "which body line is this heading on" is a query.
#[test]
fn the_document_serves_a_heading_outline_with_body_line_numbers() {
    let (_scratch, ws) = two_committed_modules("outline");
    let (code, out, err) = run(&ws, &["q", ".modules[] | select(.name==\"alpha\") | .outline"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        json(&out),
        serde_json::json!([
            { "level": 1, "line": 1, "text": "alpha" },
            { "level": 2, "line": 5, "text": "details" },
        ])
    );

    // The working-tree document serves the pending headings instead.
    write(
        &ws.join("crates/alpha/alpha.napl"),
        &format!("{ALPHA_PROMPT}\n## added later\n\nPending prose.\n"),
    );
    let (code, out, err) = run(
        &ws,
        &[
            "q",
            ".modules[] | select(.name==\"alpha\") | [.outline[].text]",
            "--working-tree",
        ],
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        json(&out),
        serde_json::json!(["alpha", "details", "added later"])
    );
}

/// The working-tree view transports file associations and refuses to invent one:
/// the shifted section keeps its files, the rewritten one serves none and says so,
/// and no file is ever re-attached by range arithmetic over the moved body.
#[test]
fn a_transported_section_keeps_its_files_and_a_rewritten_one_serves_none_unproven() {
    let (_scratch, ws) = two_committed_modules("unproven");
    write(
        &ws.join("crates/alpha/alpha.napl"),
        &ALPHA_PROMPT
            .replace("---\n# alpha", "---\nA new opening paragraph.\n\n# alpha")
            .replace("More prose about alpha.", "Something else entirely, reworded."),
    );

    let (code, out, err) = run(&ws, &["q", ".", "--working-tree"]);
    assert_eq!(code, 0, "{err}");
    let document = json(&out);
    assert_eq!(document["workingTree"], true);
    let sections = module_of(&document, "alpha")["sections"].as_array().unwrap();
    assert_eq!(sections.len(), 2, "one section per pending heading block");

    let shifted = &sections[0];
    assert_eq!(shifted["associationUnproven"], false);
    let files: Vec<&str> = shifted["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file["path"].as_str().unwrap())
        .collect();
    assert_eq!(
        files,
        vec!["crates/alpha/src/api.rs"],
        "the claim the diff proved is served intact: {shifted}"
    );
    assert!(
        shifted["files"][0].get("head").is_none(),
        "a working-tree file ref invents no committed hash: {shifted}"
    );

    let rewritten = &sections[1];
    assert_eq!(rewritten["associationUnproven"], true);
    assert_eq!(
        rewritten["files"],
        serde_json::json!([]),
        "an unproven association serves no files: {rewritten}"
    );
    // The file the rewritten section used to own is not re-attached anywhere.
    let attached: Vec<&str> = sections
        .iter()
        .flat_map(|section| section["files"].as_array().unwrap())
        .map(|file| file["path"].as_str().unwrap())
        .collect();
    assert!(
        !attached.contains(&"crates/alpha/src/extra.rs"),
        "no overlap re-association happened: {attached:?}"
    );
}

/// The headless-prerequisite set is exactly `diff`, `blame`, and `notes add`: a
/// note attaches to a recorded transition, and a workspace with no head has none.
#[test]
fn notes_add_in_a_headless_workspace_answers_with_the_prerequisite_sequence() {
    let scratch = scratch("headless-notes");
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    let (code, _, err) = run(&ws, &["init"]);
    assert_eq!(code, 0, "{err}");

    let (code, out, err) = run(
        &ws,
        &["notes", "add", "--to", "crates/x/src/a.rs", "--note", "hi"],
    );
    assert_eq!(code, 2, "the pinned usage-error code");
    assert!(out.is_empty(), "no empty success shape on stdout: {out}");
    let payload = json(&err);
    assert_eq!(payload["outcome"], "prerequisite");
    assert_eq!(payload["missing"], "head");
    assert_eq!(payload["command"], "napl notes add");

    // `log` and `show` keep their committed contracts and answer honestly.
    let (code, out, err) = run(&ws, &["log"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(json(&out)["entries"], serde_json::json!([]));
}

// ------------------------------------------- the cold path and whole claims

/// The whole cold path, from an empty directory to a verified first commit,
/// through the real binary and nothing else.
///
/// This is the sequence a first-time user types, and every step of it has to
/// work without the escape hatch: `init`, write a prompt, write the code,
/// `add --module`, `commit`. The attribution that comes out is present and
/// fresh, never absent, and `--no-verify` appears nowhere.
#[test]
fn a_cold_workspace_reaches_a_verified_first_commit_with_no_attribution_flag() {
    let scratch = scratch("cold-first");
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(&ws).unwrap();

    let (code, out, err) = run(&ws, &["init"]);
    assert_eq!(code, 0, "{err}");
    let steps = json(&out)["nextSteps"].clone();
    // init teaches this exact sequence, and the sequence ends by pointing at the
    // one prerequisite lint will later refuse without.
    let sequence: Vec<String> = steps["sequence"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["command"].as_str().unwrap().to_string())
        .collect();
    assert!(
        sequence.last().unwrap().contains("lint"),
        "the sequence ends with the lint forward pointer: {sequence:?}"
    );
    let forward = steps["sequence"].as_array().unwrap().last().unwrap();
    assert_eq!(forward["forward"], serde_json::json!(true));
    assert!(
        forward["step"].as_str().unwrap().contains("roots"),
        "the forward pointer names the roots declaration: {forward}"
    );

    write(&ws.join("crates/solo/solo.napl"), "---\nmodule: solo\ndeps: []\ntargets: [rust]\n---\n# solo\n\nSolo exposes one function.\n");
    write(
        &ws.join("crates/solo/Cargo.toml"),
        "[package]\nname = \"solo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write(&ws.join("crates/solo/src/api.rs"), "pub fn solo() -> u32 {\n    1\n}\n");

    let (code, out, err) = run(&ws, &["add", "--module", "solo"]);
    assert_eq!(code, 0, "the cold add stages with no flags: {err}{out}");
    let staged = json(&out);
    assert_eq!(staged["outcome"], "staged");
    let record = staged["record"].as_str().unwrap().to_string();

    // The map is recorded as whole claims: no line count was ever transcribed.
    let map = read(&ws.join(&record).join("attribution.yaml"));
    assert!(map.contains("promptLines: whole"), "{map}");
    assert!(map.contains("lines: whole"), "{map}");

    let (code, out, err) = run(&ws, &["commit"]);
    assert_eq!(code, 0, "the bare commit installs: {err}{out}");
    let payload = json(&out);
    assert_eq!(payload["outcomes"][0]["outcome"], "success");

    let (code, out, err) = run(&ws, &["status"]);
    assert_eq!(code, 0, "{err}");
    let status = json(&out);
    assert_eq!(status["pending"], serde_json::json!([]));
    assert_eq!(status["modules"][0]["attribution"]["status"], "fresh");
}

/// A whole claim survives its file growing, because it stores no number that
/// growth could invalidate. Re-adding after the file doubles needs no map and no
/// retranscription.
#[test]
fn a_whole_claim_survives_the_file_growing() {
    let scratch = scratch("whole-growth");
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    assert_eq!(run(&ws, &["init"]).0, 0);
    write(&ws.join("crates/solo/solo.napl"), "---\nmodule: solo\ndeps: []\ntargets: [rust]\n---\n# solo\n\nSolo exposes functions.\n");
    write(
        &ws.join("crates/solo/Cargo.toml"),
        "[package]\nname = \"solo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write(&ws.join("crates/solo/src/api.rs"), "pub fn one() -> u32 {\n    1\n}\n");
    let (code, out, err) = run(&ws, &["add", "--module", "solo"]);
    assert_eq!(code, 0, "{err}{out}");
    let first = json(&out)["record"].as_str().unwrap().to_string();
    assert_eq!(run(&ws, &["commit", "--staged", &first]).0, 0);

    // The file more than doubles. A numeric claim would now be out of date; a
    // whole claim is still exactly as true as it was.
    write(
        &ws.join("crates/solo/src/api.rs"),
        "pub fn one() -> u32 {\n    1\n}\n\npub fn two() -> u32 {\n    2\n}\n\npub fn three() -> u32 {\n    3\n}\n",
    );
    let (code, out, err) = run(&ws, &["add", "--module", "solo"]);
    assert_eq!(code, 0, "the whole claim transports across growth: {err}{out}");
    let record = json(&out)["record"].as_str().unwrap().to_string();
    let map = read(&ws.join(&record).join("attribution.yaml"));
    assert!(map.contains("lines: whole"), "still whole after growth: {map}");

    let (code, out, err) = run(&ws, &["commit", "--staged", &record]);
    assert_eq!(code, 0, "{err}{out}");
    let (code, out, _) = run(&ws, &["status"]);
    assert_eq!(code, 0);
    assert_eq!(json(&out)["modules"][0]["attribution"]["status"], "fresh");
}

/// `--check` runs the whole pipeline, transport verdict included, and writes
/// nothing: no staged record, no staging directory entry, no store byte moved.
#[test]
fn add_check_reports_the_verdict_and_writes_nothing() {
    let (_scratch, ws) = two_committed_modules("check-dry");
    let before_store = footprint_of(&ws.join(".napl"));

    // A clean transport: the dry run says it would stage, and stages nothing.
    let (code, out, err) = run(&ws, &["add", "--module", "beta", "--check"]);
    assert_eq!(code, 0, "{err}{out}");
    let payload = json(&out);
    assert_eq!(payload["outcome"], "would-stage");
    assert_eq!(payload["staged"], serde_json::json!(false));
    assert_eq!(footprint_of(&ws.join(".napl")), before_store, "the dry run wrote nothing");

    // A refusing transport: the dry run reports the same listing the real add
    // would, and still writes nothing.
    write(
        &ws.join("crates/alpha/alpha.napl"),
        "---\nmodule: alpha\ndeps: []\ntargets: [rust]\n---\n# alpha rewritten\n\nCompletely different prose.\n\n## details\n\nMore prose about alpha.\n",
    );
    let (code, out, _) = run(&ws, &["add", "--module", "alpha", "--check"]);
    assert_ne!(code, 0, "an unaffirmed rewrite refuses under --check too: {out}");
    let payload = json(&out);
    assert_eq!(payload["outcome"], "invalid-candidate");
    assert!(
        !payload["listedClaims"].as_array().unwrap().is_empty(),
        "the dry run lists the claims needing affirmation: {payload}"
    );
    assert_eq!(
        footprint_of(&ws.join(".napl")),
        before_store,
        "a refusing dry run wrote nothing either"
    );
}

/// A file that is new in a crate several modules share matches every one of
/// their identical globs and is committed by none of them, so neither the
/// manifest nor the globs can name an owner. `--module` is how the author says
/// which one it is.
#[test]
fn an_explicit_module_stages_a_new_path_in_a_shared_crate() {
    let (_scratch, ws) = shared_crate_two_modules("shared-explicit");

    // Without `--module` the path is genuinely ambiguous and add says so.
    write(&ws.join("crates/shared/src/fresh.rs"), "pub fn fresh() -> u32 {\n    3\n}\n");
    let (code, _, err) = run(&ws, &["add", "crates/shared/src/fresh.rs"]);
    assert_eq!(code, 2, "an unattributable path is a usage error");
    assert!(
        json(&err)["detail"].as_str().unwrap().contains("crates/shared"),
        "the refusal names the owned globs that exist: {err}"
    );

    // Named explicitly, it stages under exactly that module.
    let (code, out, err) = run(
        &ws,
        &["add", "crates/shared/src/fresh.rs", "--module", "two"],
    );
    assert_eq!(code, 0, "{err}{out}");
    let payload = json(&out);
    assert_eq!(payload["outcome"], "staged");
    assert_eq!(payload["module"], "two");

    let record = payload["record"].as_str().unwrap().to_string();
    let staged: Vec<String> = staged_files(&ws, &record)
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    assert!(
        staged.contains(&"crates/shared/src/fresh.rs".to_string()),
        "the new file is in the staged tree: {staged:?}"
    );

    let (code, out, err) = run(&ws, &["commit", "--staged", &record]);
    assert_eq!(code, 0, "{err}{out}");
    assert_eq!(json(&out)["outcome"], "success");
}

/// A bare `napl commit` installs every staged record in dependency wave order,
/// one outcome per record, with no hand sequencing.
#[test]
fn a_bare_commit_installs_every_staged_record_in_wave_order() {
    let (_scratch, ws) = two_committed_modules("bare-commit");
    // The fixture's own records are still staged: commit installs a record, it
    // does not sweep it. Sweeping first is what makes this batch exactly the two
    // records under test.
    assert_eq!(run(&ws, &["gc", "--apply"]).0, 0);

    write(&ws.join("crates/alpha/src/api.rs"), "pub fn one() -> u32 {\n    1\n}\n\n// tail, edited\n");
    write(&ws.join("crates/beta/src/api.rs"), "pub fn beta() -> u32 {\n    9\n}\n\n// tail, edited\n");

    // One add per module, then one commit for both.
    for module in ["alpha", "beta"] {
        let (code, out, err) = run(&ws, &["add", "--module", module]);
        assert_eq!(code, 0, "{err}{out}");
    }
    let (code, out, err) = run(&ws, &["commit"]);
    assert_eq!(code, 0, "{err}{out}");
    let payload = json(&out);
    let outcomes = payload["outcomes"].as_array().unwrap();
    assert_eq!(outcomes.len(), 2, "one outcome per record: {payload}");
    for outcome in outcomes {
        assert_eq!(outcome["outcome"], "success", "{payload}");
    }
    let order: Vec<&str> = payload["order"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap())
        .collect();
    assert_eq!(order, vec!["alpha", "beta"], "wave order, not filesystem order: {payload}");

    // Both are installed and nothing is left pending.
    let (code, out, _) = run(&ws, &["status"]);
    assert_eq!(code, 0);
    assert_eq!(json(&out)["pending"], serde_json::json!([]));
}

/// Staged records are disposable litter: `gc` reports them among the
/// unreachable, and `gc --apply` sweeps the staging directory.
#[test]
fn gc_reports_staged_records_and_apply_sweeps_them() {
    let (_scratch, ws) = two_committed_modules("gc-staging");
    write(&ws.join("crates/beta/src/api.rs"), "pub fn beta() -> u32 {\n    9\n}\n\n// tail, swept\n");
    let (code, out, err) = run(&ws, &["add", "--module", "beta"]);
    assert_eq!(code, 0, "{err}{out}");
    let record = json(&out)["record"].as_str().unwrap().to_string();
    assert!(ws.join(&record).is_dir(), "the record is on disk");

    let (code, out, err) = run(&ws, &["gc"]);
    assert_eq!(code, 0, "{err}");
    let listed: Vec<String> = json(&out)["stagedRecords"]
        .as_array()
        .expect("gc reports staged records")
        .iter()
        .map(|entry| entry.as_str().unwrap().to_string())
        .collect();
    assert!(listed.contains(&record), "gc lists the staged record: {listed:?}");
    assert!(ws.join(&record).is_dir(), "reporting sweeps nothing");

    let (code, _, err) = run(&ws, &["gc", "--apply"]);
    assert_eq!(code, 0, "{err}");
    assert!(!ws.join(&record).exists(), "--apply sweeps the staging directory");

    // Nothing reachable was touched: the store is still healthy and the
    // committed modules are still committed.
    let (code, _, err) = run(&ws, &["fsck"]);
    assert_eq!(code, 0, "the store stays healthy: {err}");
    let (code, out, _) = run(&ws, &["status"]);
    assert_eq!(code, 0);
    assert_eq!(json(&out)["modules"].as_array().unwrap().len(), 2);
}

/// Every entry under a directory, recursively, so "wrote nothing" is checked.
fn footprint_of(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    walk_footprint(dir, dir, &mut out);
    out.sort();
    out
}

fn walk_footprint(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        out.push(path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"));
        if path.is_dir() {
            walk_footprint(root, &path, out);
        }
    }
}

/// A workspace whose one crate is described by two prompts, so both modules
/// declare the identical owned globs and no new path under them is
/// attributable by the globs alone.
fn shared_crate_two_modules(label: &str) -> (Scratch, PathBuf) {
    let scratch = scratch(label);
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    assert_eq!(run(&ws, &["init"]).0, 0);
    write(
        &ws.join("crates/shared/one.napl"),
        "---\nmodule: one\ndeps: []\ntargets: [rust]\n---\n# one\n\nOne exposes a function.\n",
    );
    write(
        &ws.join("crates/shared/two.napl"),
        "---\nmodule: two\ndeps: []\ntargets: [rust]\n---\n# two\n\nTwo exposes a function.\n",
    );
    write(
        &ws.join("crates/shared/Cargo.toml"),
        "[package]\nname = \"shared\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );

    let one = scratch.root.join("candidate-one");
    write(&one.join("crates/shared/src/one.rs"), "pub fn one() -> u32 {\n    1\n}\n");
    let (code, out, err) = run(&ws, &["add", one.to_str().unwrap(), "--module", "one"]);
    assert_eq!(code, 0, "{err}{out}");
    let record = json(&out)["record"].as_str().unwrap().to_string();
    assert_eq!(run(&ws, &["commit", "--staged", &record]).0, 0);

    let two = scratch.root.join("candidate-two");
    write(&two.join("crates/shared/src/two.rs"), "pub fn two() -> u32 {\n    2\n}\n");
    let (code, out, err) = run(&ws, &["add", two.to_str().unwrap(), "--module", "two"]);
    assert_eq!(code, 0, "{err}{out}");
    let record = json(&out)["record"].as_str().unwrap().to_string();
    assert_eq!(run(&ws, &["commit", "--staged", &record]).0, 0);

    (scratch, ws)
}
