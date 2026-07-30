//! The wave-6 amendment, end to end against the real binary.
//!
//! Every contract here is about what a caller reads: a gate that refuses bytes
//! the pinned grammar cannot parse, an extraction that says parse-failed instead
//! of serving an empty surface, a lint that names the scope it judged, a
//! reference that carries its own evidence and affirms itself at the next add, a
//! map reader that answers with a line and a construct, and a help page that
//! teaches the contract before the first refusal.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{scratch, write, Scratch};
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

fn add_and_commit(ws: &Path, module: &str) {
    let (code, out, err) = run(ws, &["add", "--module", module]);
    assert_eq!(code, 0, "add of {module} failed: {err}{out}");
    let record = json(&out)["record"].as_str().unwrap().to_string();
    let (code, out, err) = run(ws, &["commit", "--staged", &record]);
    assert_eq!(code, 0, "commit of {module} failed: {err}{out}");
}

/// A committed one-module workspace whose prompt declares its own root, so the
/// graph scope has its prerequisite and the two lint scopes can be told apart.
///
/// `map` is the attribution the fixture commits, or `None` for the trivial whole
/// map a first add stages by itself. A narrow map is what lets a later rewrite
/// genuinely refuse to transport, which is the only way to test what affirms it.
fn committed_base_with(label: &str, map: Option<&str>) -> (Scratch, PathBuf) {
    let (scratch, ws) = fresh(label);
    write(
        &ws.join("crates/base/base.napl"),
        "---\nmodule: base\ndeps: []\nroots: [base]\ntargets: [rust]\n---\n# base\n\nBase exposes one function.\n\n## details\n\nMore prose about base.\n",
    );
    write(
        &ws.join("crates/base/src/api.rs"),
        "pub fn one() -> u32 {\n    1\n}\n\n// tail\n",
    );
    match map {
        None => add_and_commit(&ws, "base"),
        Some(text) => {
            let path = scratch.root.join(format!("{label}-map.yaml"));
            write(&path, text);
            let (code, out, err) = run(
                &ws,
                &[
                    "add",
                    "--module",
                    "base",
                    "--attribution",
                    path.to_str().unwrap(),
                ],
            );
            assert_eq!(code, 0, "the fixture stages: {err}{out}");
            let record = json(&out)["record"].as_str().unwrap().to_string();
            let (code, out, err) = run(&ws, &["commit", "--staged", &record]);
            assert_eq!(code, 0, "the fixture commits: {err}{out}");
        }
    }
    (scratch, ws)
}

fn committed_base(label: &str) -> (Scratch, PathBuf) {
    committed_base_with(label, None)
}

/// The same workspace whose committed map is one narrow claim over the first
/// three lines of the owned file: a rewrite of those lines has nowhere to
/// transport to, so what carries it afterwards is evidence and not luck.
fn committed_narrow_base(label: &str) -> (Scratch, PathBuf) {
    committed_base_with(
        label,
        Some(
            "module: \"base\"\ntarget: \"rust\"\nstale: false\nentries:\n  - promptLines:\n      - 1\n      - 3\n    file: \"crates/base/src/api.rs\"\n    lines:\n      - 1\n      - 3\n    note: \"the first block describes the one function\"\n",
        ),
    )
}

/// The same workspace whose committed map is a single law: an entry that owns no
/// file, so the only reference a code edit can touch is one a verb recorded.
fn committed_law_base(label: &str) -> (Scratch, PathBuf) {
    committed_base_with(
        label,
        Some(
            "module: \"base\"\ntarget: \"rust\"\nstale: false\nentries:\n  - promptLines: whole\n    law: true\n    note: \"a law: the whole prompt governs the module\"\n",
        ),
    )
}

// ------------------------------------------------------------ 1. the parse gate

/// A staged file the pinned grammar cannot parse refuses the record, and the
/// refusal names the file, the first error's line, and the malformed region.
/// Nothing publishes.
#[test]
fn add_refuses_a_candidate_whose_source_does_not_parse_naming_file_and_line() {
    let (_scratch, ws) = committed_base("gate-add");
    write(
        &ws.join("crates/base/src/api.rs"),
        "pub fn one() -> u32 {\n    1\n}\n\npub fn ( broken {{{\n",
    );

    let (code, out, err) = run(&ws, &["add", "--module", "base"]);
    assert_eq!(code, 20, "the gate refuses: {err}{out}");
    let payload = json(&out);
    assert_eq!(payload["outcome"], "invalid-candidate");
    assert_eq!(payload["semanticStatePublished"], false);
    assert_eq!(payload["parseFailure"]["file"], "crates/base/src/api.rs");
    let line = payload["parseFailure"]["line"].as_u64().unwrap();
    assert!(line >= 4, "the first error is located, not guessed: {out}");
    assert!(
        payload["parseFailure"]["malformedRegion"]["text"]
            .as_str()
            .is_some_and(|text| !text.is_empty()),
        "the malformed region is served: {out}"
    );
    assert_eq!(payload["scope"], "source syntax", "syntax and only syntax");

    // Nothing staged, so nothing can install later either.
    let staging = ws.join(".napl/staging");
    assert!(
        !staging.exists() || std::fs::read_dir(&staging).unwrap().count() == 0,
        "a refused add stages no record"
    );
}

/// The gate is syntax only. Code that parses and would never compile still
/// stages: everything past syntax is the acceptance battery's job, and the gate
/// says so rather than quietly judging more than it did.
#[test]
fn the_gate_judges_syntax_and_nothing_past_it() {
    let (_scratch, ws) = committed_base("gate-syntax-only");
    write(
        &ws.join("crates/base/src/api.rs"),
        "pub fn one() -> u32 {\n    let missing: NoSuchType = undefined_symbol();\n    missing\n}\n",
    );
    let (code, out, err) = run(&ws, &["add", "--module", "base"]);
    assert_eq!(
        code, 0,
        "bytes that parse stage, whatever the type checker would say: {err}{out}"
    );
}

/// Commit re-runs the same gate when it recomputes the staged record, so bytes
/// that do not parse cannot install through a record staged by another door.
#[test]
fn commit_recomputation_refuses_staged_bytes_that_do_not_parse() {
    let (_scratch, ws) = committed_base("gate-commit");
    write(
        &ws.join("crates/base/src/api.rs"),
        "pub fn one() -> u32 {\n    1\n}\n\npub fn two() -> u32 {\n    2\n}\n",
    );
    let (code, out, err) = run(&ws, &["add", "--module", "base"]);
    assert_eq!(code, 0, "{err}{out}");
    let record = json(&out)["record"].as_str().unwrap().to_string();

    // Tamper with the ingested copy after add accepted it, and re-key the record's
    // receipt to the tampered bytes so the tree-hash guard is not what answers.
    // What is left standing between these bytes and the store is the gate commit
    // re-runs on recompute.
    let candidate_dir = ws.join(&record).join("candidate");
    write(
        &candidate_dir.join("crates/base/src/api.rs"),
        "pub fn one() -> u32 {\n    1\n}\n\npub fn ) broken {{{\n",
    );
    let ingested = napl::candidate::ingest(
        &napl::workspace::scan_candidate(&candidate_dir).expect("the staged copy scans"),
        napl::candidate::default_limits(),
    )
    .expect("the tampered bytes still ingest as bytes");
    let receipt_path = ws.join(&record).join("receipt.json");
    let mut receipt: Value =
        serde_json::from_str(&std::fs::read_to_string(&receipt_path).unwrap()).unwrap();
    receipt["candidateTreeHash"] = Value::String(ingested.tree_hash.clone());
    receipt["outputManifest"] = Value::Array(
        ingested
            .manifest
            .iter()
            .map(|(path, hash)| serde_json::json!({ "hash": hash, "path": path }))
            .collect(),
    );
    std::fs::write(
        &receipt_path,
        napl::canon::canonical_bytes(&receipt),
    )
    .unwrap();

    let (code, out, err) = run(&ws, &["commit", "--staged", &record]);
    assert!(code != 0, "unparseable bytes never install: {err}{out}");
    let payload = json(&out);
    assert_eq!(payload["outcome"], "invalid-candidate", "{out}");
    assert_eq!(payload["parseFailure"]["file"], "crates/base/src/api.rs");
    assert_eq!(payload["semanticStatePublished"], false);
}

// ------------------------------------- 1b. the gate at the empty placement root

/// A prompt beside `.napl` places at the workspace root, and the placement root
/// is the EMPTY workspace-relative path. Every seat that resolves "the files the
/// target claims as source" has to join through the path grammar there, because
/// interpolating a separator produces `/src/`, which matches nothing: the gate
/// would then answer would-stage over a file that does not parse, and the scan
/// would report a file count of zero with a committed module present.
fn root_workspace(label: &str) -> (Scratch, PathBuf) {
    let (scratch, ws) = fresh(label);
    write(
        &ws.join("tiny.napl"),
        "---\nmodule: tiny\ndeps: []\nroots: [tiny]\ntargets: [rust]\n---\nImplement pub fn add_one.\n",
    );
    (scratch, ws)
}

#[test]
fn the_parse_gate_judges_a_root_level_workspaces_source_files() {
    let (_scratch, ws) = root_workspace("root-gate");
    write(&ws.join("src/tiny.rs"), "pub fn {");

    // The dry run refuses rather than claiming it judged a file it never found.
    let (code, out, err) = run(&ws, &["add", "--module", "tiny", "--check"]);
    assert_eq!(
        code, 20,
        "the gate resolves source files at the empty placement root: {err}{out}"
    );
    let payload = json(&out);
    assert_eq!(payload["outcome"], "invalid-candidate");
    assert_eq!(payload["parseFailure"]["file"], "src/tiny.rs");
    assert_eq!(payload["parseFailure"]["line"], 1);
    assert!(
        !payload["parseFailure"]["malformedRegion"]["text"]
            .as_str()
            .unwrap()
            .is_empty(),
        "{out}"
    );
    // The path it names carries no fabricated leading separator.
    assert!(
        !payload["parseFailure"]["file"]
            .as_str()
            .unwrap()
            .starts_with('/'),
        "a root-level path is relative: {out}"
    );

    // And the real add refuses the same way, publishing nothing.
    let (code, out, err) = run(&ws, &["add", "--module", "tiny"]);
    assert_eq!(code, 20, "{err}{out}");
    let payload = json(&out);
    assert_eq!(payload["outcome"], "invalid-candidate");
    assert_eq!(payload["parseFailure"]["file"], "src/tiny.rs");
    assert_eq!(payload["semanticStatePublished"], false);
    let staging = ws.join(".napl/staging");
    assert!(
        !staging.exists() || std::fs::read_dir(&staging).unwrap().count() == 0,
        "nothing staged at the root placement either"
    );
}

#[test]
fn the_source_scan_reads_a_root_level_workspaces_files() {
    let (_scratch, ws) = root_workspace("root-scan");
    write(
        &ws.join("src/tiny.rs"),
        "pub fn add_one(n: u32) -> u32 {\n    n + 1\n}\n",
    );
    add_and_commit(&ws, "tiny");

    // A committed module means the scan has something to read, and it reads it.
    let (code, out, err) = run(&ws, &["lint", "rust"]);
    assert_eq!(code, 0, "{err}{out}");
    let scan = &json(&out)["sourceSyntax"];
    assert!(
        scan["filesScanned"].as_u64().unwrap() >= 1,
        "a committed module at the workspace root is scanned, not skipped: {out}"
    );
    assert_eq!(scan["findings"].as_array().unwrap().len(), 0);
    assert_eq!(scan["scope"], "source syntax");
    assert_eq!(scan["rootsRequired"], false);

    // Break it, and the scan reports the finding with file and first error line.
    write(
        &ws.join("src/tiny.rs"),
        "pub fn add_one(n: u32) -> u32 {\n    n + 1\n}\n\npub fn {",
    );
    let (_, out, err) = run(&ws, &["lint", "rust"]);
    let scan = &json(&out)["sourceSyntax"];
    assert!(scan["filesScanned"].as_u64().unwrap() >= 1, "{err}{out}");
    let findings = scan["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1, "one finding per failing file: {out}");
    assert_eq!(findings[0]["file"], "src/tiny.rs");
    assert_eq!(findings[0]["line"], 5);
}

/// The extractor resolves the same file set as the gate, so a root-level module's
/// public API is recorded rather than silently read as empty.
#[test]
fn extraction_resolves_source_files_at_the_empty_placement_root() {
    let target = napl::target::builtin_target("rust").expect("the rust target exists");
    let mut files: std::collections::BTreeMap<String, Vec<u8>> = Default::default();
    files.insert(
        "src/tiny.rs".to_string(),
        b"pub fn add_one(n: u32) -> u32 {\n    n + 1\n}\n".to_vec(),
    );
    let items =
        napl::surface::extract_surface(&target, "", &files).expect("root placement extracts");
    assert_eq!(
        items.len(),
        1,
        "the empty placement root is a real root, not a prefix that matches nothing"
    );
    assert_eq!(items[0].path, "tiny::add_one");

    // And the gate agrees about which files it judges.
    assert!(napl::surface::is_target_source(&target, "", "src/tiny.rs"));
    assert!(!napl::surface::is_target_source(&target, "", "/src/tiny.rs"));
    assert!(napl::surface::is_target_source(
        &target,
        "crates/base",
        "crates/base/src/api.rs"
    ));
}

// --------------------------------------------------- 2. surface honesty

/// A module with no committed state under the target has no recorded surface.
/// Answering with an empty item list would read as a real surface with nothing
/// public, so the answer names the absent baseline instead.
#[test]
fn surface_for_an_uncommitted_module_says_untracked_never_an_empty_list() {
    let (_scratch, ws) = committed_base("surface-untracked");
    write(
        &ws.join("crates/pending/pending.napl"),
        "---\nmodule: pending\ndeps: []\ntargets: [rust]\n---\n# pending\n\nNever committed.\n",
    );

    let (code, out, err) = run(&ws, &["surface", "rust", "--module", "pending"]);
    assert_eq!(code, 0, "an honest absence is a success shape: {err}{out}");
    let payload = json(&out);
    assert_eq!(payload["tracked"], false);
    assert!(
        payload.get("items").is_none(),
        "no empty item list is served: {out}"
    );
    let reason = payload["reason"].as_str().unwrap();
    assert!(reason.contains("no committed state"), "{out}");
    assert!(reason.contains("baseline"), "{out}");

    // A committed module still answers with its items, marked tracked.
    let (code, out, err) = run(&ws, &["surface", "rust", "--module", "base"]);
    assert_eq!(code, 0, "{err}{out}");
    let payload = json(&out);
    assert_eq!(payload["tracked"], true);
    assert!(!payload["items"].as_array().unwrap().is_empty(), "{out}");
}

/// Extraction over bytes that do not parse answers a parse failure naming the
/// file and the first error's line, distinct from a genuinely empty surface, in
/// the seat that extracts from the working tree.
#[test]
fn extraction_over_unparseable_bytes_answers_parse_failed_never_an_empty_surface() {
    let target = napl::target::builtin_target("rust").expect("the rust target exists");
    let mut files: std::collections::BTreeMap<String, Vec<u8>> = Default::default();
    files.insert(
        "crates/base/src/api.rs".to_string(),
        b"pub fn one() -> u32 {\n    1\n}\n\npub fn ( broken {{{\n".to_vec(),
    );

    let err = napl::surface::extract_surface(&target, "crates/base", &files)
        .expect_err("unparseable bytes never extract as an empty surface");
    assert!(err.detail.contains("crates/base/src/api.rs"), "{}", err.detail);
    assert!(err.detail.contains("parse error"), "{}", err.detail);
    let data = err.data.expect("the failure carries its structured facts");
    assert_eq!(data["parseFailure"]["file"], "crates/base/src/api.rs");
    assert!(data["parseFailure"]["line"].as_u64().unwrap() >= 4);
    assert_eq!(data["scope"], "source syntax");

    // A file that parses and exports nothing is a different answer: empty.
    files.insert(
        "crates/base/src/api.rs".to_string(),
        b"fn private() -> u32 {\n    1\n}\n".to_vec(),
    );
    let items = napl::surface::extract_surface(&target, "crates/base", &files)
        .expect("bytes that parse extract");
    assert!(
        items.is_empty(),
        "an empty item list always means parsed and nothing public"
    );
}

// ------------------------------------------------------- 3. lint's two scopes

/// `napl lint <target-name>` is also the source-language scan: it parses every
/// committed module's owned working-tree file under that target and reports one
/// finding per file that fails, needing no roots to do it.
#[test]
fn lint_of_a_target_reports_a_parse_finding_per_malformed_working_tree_file() {
    let (_scratch, ws) = committed_base("lint-source");

    // A clean tree first: empty findings, and the payload names its scope so the
    // emptiness is never read wider than the scan that produced it.
    let (code, out, err) = run(&ws, &["lint", "rust"]);
    assert_eq!(code, 0, "{err}{out}");
    let payload = json(&out);
    assert_eq!(payload["sourceSyntax"]["scope"], "source syntax");
    assert_eq!(payload["sourceSyntax"]["rootsRequired"], false);
    assert_eq!(payload["scope"], "graph", "the graph report names its scope");
    assert_eq!(
        payload["sourceSyntax"]["findings"].as_array().unwrap().len(),
        0
    );
    assert!(
        payload["sourceSyntax"]["filesScanned"].as_u64().unwrap() >= 1,
        "the scan actually read something: {out}"
    );

    // Now break the committed file in the working tree.
    write(
        &ws.join("crates/base/src/api.rs"),
        "pub fn one() -> u32 {\n    1\n}\n\npub fn ( broken {{{\n",
    );
    let (_, out, err) = run(&ws, &["lint", "rust"]);
    let payload = json(&out);
    let findings = payload["sourceSyntax"]["findings"]
        .as_array()
        .unwrap_or_else(|| panic!("the scan reports findings: {err}{out}"));
    assert_eq!(findings.len(), 1, "one finding per failing file: {out}");
    assert_eq!(findings[0]["kind"], "source-parse-error");
    assert_eq!(findings[0]["file"], "crates/base/src/api.rs");
    assert!(findings[0]["line"].as_u64().unwrap() >= 4);
    assert_eq!(findings[0]["scope"], "source syntax");
}

/// With no roots declared the graph scope still refuses loudly, and the refusal
/// names its scope and carries the source scan, which never needed roots.
#[test]
fn the_roots_refusal_names_its_scope_and_still_serves_the_source_scan() {
    let (_scratch, ws) = fresh("lint-refusal-scope");
    write(
        &ws.join("crates/base/base.napl"),
        "---\nmodule: base\ndeps: []\ntargets: [rust]\n---\n# base\n\nNo roots declared.\n",
    );
    write(&ws.join("crates/base/src/api.rs"), "pub fn one() -> u32 {\n    1\n}\n");
    add_and_commit(&ws, "base");

    let (code, out, err) = run(&ws, &["lint", "rust"]);
    assert_eq!(code, 2, "the graph scope refuses without roots: {out}");
    assert!(out.is_empty(), "a refusal writes no stdout");
    let payload = json(&err);
    assert_eq!(payload["scope"], "graph");
    assert_eq!(payload["unreachableAnalysis"], "refused");
    assert!(payload.get("findings").is_none());
    assert_eq!(payload["sourceSyntax"]["scope"], "source syntax");
    assert_eq!(payload["sourceSyntax"]["rootsRequired"], false);
}

// ------------------------------------------- 4. the map reader's two spellings

/// Flow and block spellings of one attribution map are one map, because both
/// reduce to the same values under the body-directive value grammar.
#[test]
fn flow_and_block_spellings_of_one_attribution_map_parse_identically() {
    let block = "module: \"base\"\ntarget: \"rust\"\nstale: false\nentries:\n  - promptLines:\n      - 1\n      - 3\n    file: \"crates/base/src/api.rs\"\n    lines:\n      - 1\n      - 3\n    note: \"one\"\n";
    let flow = "module: \"base\"\ntarget: \"rust\"\nstale: false\nentries:\n  - {promptLines: [1, 3], file: \"crates/base/src/api.rs\", lines: [1, 3], note: \"one\"}\n";
    let mixed = "module: \"base\"\ntarget: \"rust\"\nstale: false\nentries:\n  - promptLines: [1, 3]\n    file: \"crates/base/src/api.rs\"\n    lines: [1, 3]\n    note: \"one\"\n";

    let a = napl::attribution::parse(block).expect("the block spelling reads");
    let b = napl::attribution::parse(flow).expect("the flow spelling reads");
    let c = napl::attribution::parse(mixed).expect("the mixed spelling reads");
    assert_eq!(a, b, "flow and block are one map");
    assert_eq!(a, c, "a flow value inside a block entry is the same value");
    assert_eq!(a.entries.len(), 1);
    assert_eq!(a.entries[0].line_start, 1);
    assert_eq!(a.entries[0].line_end, 3);
}

/// A map that fails mid-parse names the exact line and the construct that
/// stopped the reader, beside the full contract, never a bare "carries no
/// entries".
#[test]
fn a_map_failing_mid_parse_names_the_line_and_construct_beside_the_contract() {
    let (_scratch, ws) = committed_base("map-error");
    let map = ws.join("bad-map.yaml");
    // Line 5 opens an entry whose flow sequence never closes.
    write(
        &map,
        "module: \"base\"\ntarget: \"rust\"\nstale: false\nentries:\n  - promptLines: [1, 3\n    file: \"crates/base/src/api.rs\"\n",
    );

    let (code, out, err) = run(
        &ws,
        &[
            "add",
            "--module",
            "base",
            "--attribution",
            map.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 20, "{err}{out}");
    let payload = json(&out);
    assert_eq!(payload["stoppedAt"]["line"], 5, "the exact line: {out}");
    assert_eq!(payload["stoppedAt"]["construct"], "flow sequence");
    assert!(
        payload["detail"].as_str().unwrap().contains("line 5"),
        "the sentence locates it too: {out}"
    );
    assert!(
        !payload["mapContract"]["example"]
            .as_str()
            .unwrap()
            .is_empty(),
        "the contract and its worked example ride the refusal: {out}"
    );
    assert!(
        payload["mapContract"]["fields"].as_array().unwrap().len() >= 8,
        "every field is listed: {out}"
    );

    // A map that parses into nothing is located too, at its `entries:` line.
    write(&map, "module: \"base\"\ntarget: \"rust\"\nstale: false\nentries:\n");
    let (code, out, _) = run(
        &ws,
        &[
            "add",
            "--module",
            "base",
            "--attribution",
            map.to_str().unwrap(),
        ],
    );
    assert_eq!(code, 20, "{out}");
    let payload = json(&out);
    assert_eq!(payload["stoppedAt"]["line"], 4);
    assert_eq!(payload["stoppedAt"]["construct"], "entries sequence");
}

// ------------------------------------------------------------- 5. help teaches

/// The map contract is learnable from help instead of from trial and error:
/// `help add` and `add --help` serve the same fields and worked example a
/// refusal carries, and neither touches the store.
#[test]
fn add_help_carries_the_complete_attribution_map_contract_and_example() {
    let (_scratch, ws) = committed_base("help-add");
    let before = json(&run(&ws, &["status"]).1)["head"]
        .as_str()
        .unwrap()
        .to_string();

    for invocation in [
        vec!["help", "add"],
        vec!["add", "--help"],
        vec!["add", "-h"],
    ] {
        let (code, out, err) = run(&ws, &invocation);
        assert_eq!(code, 0, "{invocation:?}: {err}{out}");
        let payload = json(&out);
        let contract = &payload["attributionMap"];
        assert_eq!(contract["flag"], "--attribution", "{out}");
        let names: Vec<&str> = contract["fields"]
            .as_array()
            .expect("the contract lists its fields")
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
        ] {
            assert!(names.contains(&expected), "{expected} is taught: {out}");
        }
        assert!(
            contract["example"].as_str().unwrap().contains("entries:"),
            "the worked example is complete: {out}"
        );
        assert!(
            contract["spellings"].as_str().unwrap().contains("flow"),
            "help teaches that flow and block are one map: {out}"
        );
    }

    // Help is a pure read.
    assert_eq!(
        json(&run(&ws, &["status"]).1)["head"].as_str().unwrap(),
        before
    );

    // And the human rendering teaches the same contract from the same source.
    let (code, human, err) = run(&ws, &["help", "add", "--human"]);
    assert_eq!(code, 0, "{err}");
    assert!(human.contains("attributionMap"), "{human}");
    assert!(human.contains("entries[].promptLines"), "{human}");
    assert!(human.contains("example:"), "{human}");
}

// ------------------------------------------------- 6. log counts references

/// A reference riding a transition is provenance exactly as a note is, so the
/// log counts both and names the one hop that serves their full text.
#[test]
fn log_counts_references_and_names_show_as_the_inspection_verb() {
    let (_scratch, ws) = committed_base("log-references");

    let (code, out, err) = run(&ws, &["log"]);
    assert_eq!(code, 0, "{err}{out}");
    let payload = json(&out);
    assert_eq!(
        payload["inspect"]["command"], "napl show <transition>",
        "the payload names the inspection hop: {out}"
    );
    for entry in payload["entries"].as_array().unwrap() {
        assert!(entry["noteCount"].as_u64().is_some(), "{out}");
        assert!(entry["referenceCount"].as_u64().is_some(), "{out}");
    }

    // A capture verb's transition carries exactly the one reference it recorded.
    let reference = r#"{"direction":"code_to_prompt","module":"base","file":"crates/base/src/api.rs","lines":[1,3],"promptLines":[3,3],"note":"the one function"}"#;
    let (code, out, err) = run(
        &ws,
        &[
            "edit",
            "crates/base/src/api.rs",
            "--old-string",
            "    1\n",
            "--new-string",
            "    11\n",
            "--ref",
            reference,
        ],
    );
    assert_eq!(code, 0, "the referenced edit records: {err}{out}");

    let (code, out, err) = run(&ws, &["log"]);
    assert_eq!(code, 0, "{err}{out}");
    let payload = json(&out);
    let latest = payload["entries"].as_array().unwrap().last().unwrap();
    assert_eq!(
        latest["referenceCount"], 1,
        "the verb's transition carries one reference: {out}"
    );

    // And the named hop serves the full text.
    let transition = latest["transition"].as_str().unwrap().to_string();
    let (code, out, err) = run(&ws, &["show", &transition]);
    assert_eq!(code, 0, "{err}{out}");
    let shown = json(&out);
    assert_eq!(shown["references"].as_array().unwrap().len(), 1, "{out}");
    assert_eq!(
        shown["references"][0]["note"], "the one function",
        "the full text, not a count: {out}"
    );
}

// -------------------------------------------- 7. edit-ref self-affirmation

/// A reference the verb recorded carries the content hash of each endpoint's
/// post-edit bytes, and freshness reads those first: it stays fresh while the
/// tree holds those bytes, even though the edited file is working-tree drift.
#[test]
fn a_verb_recorded_reference_reads_fresh_until_the_tree_moves_off_its_bytes() {
    let (_scratch, ws) = committed_law_base("ref-fresh");
    let reference = r#"{"direction":"code_to_prompt","module":"base","file":"crates/base/src/api.rs","lines":[1,3],"promptLines":[3,3],"note":"the one function"}"#;
    let (code, out, err) = run(
        &ws,
        &[
            "edit",
            "crates/base/src/api.rs",
            "--old-string",
            "    1\n",
            "--new-string",
            "    11\n",
            "--ref",
            reference,
        ],
    );
    assert_eq!(code, 0, "{err}{out}");
    let recorded = json(&out);
    assert_eq!(recorded["recorded"], true);
    assert_ne!(
        recorded["reference"]["codeHash"], "unavailable",
        "the record carries the code endpoint's post-edit hash: {out}"
    );
    assert_ne!(
        recorded["reference"]["promptHash"], "unavailable",
        "and the prompt endpoint's: {out}"
    );

    // recorded: true is never followed by a stale count the verb itself caused.
    let (code, out, err) = run(&ws, &["status", "--module", "base"]);
    assert_eq!(code, 0, "{err}{out}");
    let state = &json(&out)["state"];
    assert_eq!(state["staleReferences"], 0, "the verb caused no debt: {out}");
    assert_eq!(
        state["drift"], true,
        "and the edited file is honestly still drift: {out}"
    );

    // The tree moving off the recorded bytes is what stales it.
    write(
        &ws.join("crates/base/src/api.rs"),
        "pub fn one() -> u32 {\n    111\n}\n\n// tail\n",
    );
    let (code, out, err) = run(&ws, &["status", "--module", "base"]);
    assert_eq!(code, 0, "{err}{out}");
    assert_eq!(
        json(&out)["state"]["staleReferences"], 1,
        "off the recorded bytes, it is stale: {out}"
    );
}

/// At the next add, transport seeds from the same evidence: a claim refusing in
/// a region a recorded reference covers is affirmed automatically when its
/// hashes still match, so no hand-authored map is demanded for a range a capture
/// verb already recorded.
#[test]
fn add_after_a_referenced_edit_self_affirms_and_stages_without_a_map() {
    let (_scratch, ws) = committed_narrow_base("ref-affirm");

    // A rewrite big enough that the committed whole-file claim cannot transport
    // on its own would be no test, so the reference is what does the work: the
    // region it names is rewritten wholesale.
    let reference = r#"{"direction":"code_to_prompt","module":"base","file":"crates/base/src/api.rs","lines":[1,4],"promptLines":[3,3],"note":"the rewritten block"}"#;
    let (code, out, err) = run(
        &ws,
        &[
            "edit",
            "crates/base/src/api.rs",
            "--old-string",
            "pub fn one() -> u32 {\n    1\n}\n",
            "--new-string",
            "pub fn one() -> u32 {\n    // rewritten wholesale\n    11\n}\n",
            "--ref",
            reference,
        ],
    );
    assert_eq!(code, 0, "{err}{out}");

    // No --attribution flag, and the add stages: the record is the affirmation.
    let (code, out, err) = run(&ws, &["add", "--module", "base"]);
    assert_eq!(
        code, 0,
        "the reference record affirms its own region: {err}{out}"
    );
    assert_eq!(json(&out)["outcome"], "staged");

    let record = json(&out)["record"].as_str().unwrap().to_string();
    let (code, out, err) = run(&ws, &["commit", "--staged", &record]);
    assert_eq!(code, 0, "and it installs: {err}{out}");
}

/// The shortcut never guesses. A recorded reference whose bytes moved again
/// affirms nothing, and its claim is listed in the refusal like any other.
#[test]
fn a_recorded_reference_whose_bytes_moved_again_affirms_nothing() {
    let (_scratch, ws) = committed_narrow_base("ref-moved-again");
    let reference = r#"{"direction":"code_to_prompt","module":"base","file":"crates/base/src/api.rs","lines":[1,4],"promptLines":[3,3],"note":"the rewritten block"}"#;
    let (code, out, err) = run(
        &ws,
        &[
            "edit",
            "crates/base/src/api.rs",
            "--old-string",
            "pub fn one() -> u32 {\n    1\n}\n",
            "--new-string",
            "pub fn one() -> u32 {\n    // rewritten wholesale\n    11\n}\n",
            "--ref",
            reference,
        ],
    );
    assert_eq!(code, 0, "{err}{out}");

    // A hand edit over the same region moves the tree off the recorded hashes.
    write(
        &ws.join("crates/base/src/api.rs"),
        "pub fn one() -> u32 {\n    // and then a human changed it again\n    222\n}\n\n// tail\n",
    );

    let (code, out, err) = run(&ws, &["add", "--module", "base"]);
    assert_eq!(
        code, 20,
        "mismatched hashes affirm nothing: {err}{out}"
    );
    let payload = json(&out);
    assert_eq!(payload["outcome"], "invalid-candidate");
    assert!(
        !payload["listedClaims"].as_array().unwrap().is_empty(),
        "the claim is listed like any other: {out}"
    );
    assert_eq!(
        payload["affirmedFromReferenceRecord"], 0,
        "nothing was affirmed from a record whose hashes moved: {out}"
    );
}
