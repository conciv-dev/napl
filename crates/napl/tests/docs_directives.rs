//! The docs directive family: the fence grammar, the semantic-body exclusion,
//! and example validation. These prove the vectors the napl prompt pins for the
//! docs directive.

mod common;

use common::{
    commit_with_attribution, napl, napl_json, napl_source, read, rust_candidate, scratch, write,
};
use napl::directive::split_docs;
use napl::source::parse_source;

/// Wrap a body in the smallest legal prompt, so a case can read what parsing a
/// whole source makes of it.
fn prompt(body: &str) -> String {
    format!("---\nmodule: base\ndeps: []\ntargets: [rust]\n---\n{body}")
}

#[test]
fn a_docs_fence_containing_a_code_fence_containing_three_colons_parses_as_one_fence() {
    let body = "Prose.\n\n::: docs\nHere is how a fence is spelled:\n\n```\n::: example\nnot a fence\n:::\n```\n:::\n\nMore prose.\n";
    let split = split_docs(body).expect("the code block suspends the fence stack");
    assert_eq!(split.docs.len(), 1, "one payload, not three");
    assert_eq!(split.docs[0].directive, "docs");
    assert!(
        split.docs[0].body.contains("::: example"),
        "the code block rides verbatim: {}",
        split.docs[0].body
    );
    assert_eq!(
        split.semantic, "Prose.\n\nMore prose.\n",
        "the fence is cut out of the semantic body"
    );
}

#[test]
fn a_same_count_example_fence_inside_a_docs_fence_is_a_compile_error_naming_its_line() {
    let body = "::: docs\nprose\n::: example\nnapl status\n:::\n:::\n";
    let err = split_docs(body).expect_err("directive fences do not nest");
    assert!(err.detail.contains("body line 3"), "names the inner fence line: {}", err.detail);
    assert!(err.detail.contains("do not nest"), "says why: {}", err.detail);
}

#[test]
fn a_four_colon_docs_fence_wrapping_a_three_colon_example_refuses_the_same_way() {
    let body = "::::docs\nprose\n:::example{name=\"read the head\"}\nnapl q '.head'\n:::\n::::\n";
    let err = split_docs(body).expect_err("a wider opener buys no nesting either");
    assert!(err.detail.contains("body line 3"), "names the inner fence line: {}", err.detail);
    assert!(err.detail.contains("do not nest"), "says why: {}", err.detail);
}

#[test]
fn a_heading_inside_a_prose_fence_is_prose_not_an_unclosed_fence() {
    let body = "::: docs\n# Title\n\nProse.\n\n## Sub\n\nMore prose.\n:::\n\n::: note\n## Sub\n\nA caveat.\n:::\n\n::: warning\n## Sub\n\nA hazard.\n:::\n\nSemantic prose.\n";
    let split = split_docs(body).expect("a heading inside a prose fence is markdown, not a refusal");
    assert_eq!(split.docs.len(), 3, "three payloads: {:?}", split.docs);
    assert_eq!(
        split.docs.iter().map(|fence| fence.directive.as_str()).collect::<Vec<&str>>(),
        vec!["docs", "note", "warning"],
        "the whole prose family tolerates the heading"
    );
    assert!(
        split.docs[0].body.contains("# Title") && split.docs[0].body.contains("## Sub"),
        "the headings ride inside the docs body: {}",
        split.docs[0].body
    );
    assert!(
        split.docs[1].body.contains("## Sub") && split.docs[2].body.contains("## Sub"),
        "and inside the note and the warning bodies: {} / {}",
        split.docs[1].body,
        split.docs[2].body
    );
    assert_eq!(
        split.semantic, "Semantic prose.\n",
        "and the semantic body excludes them, headings and all"
    );
}

#[test]
fn an_unclosed_note_or_warning_fence_still_refuses_at_the_end_of_the_body() {
    for directive in ["note", "warning"] {
        let body = format!("Prose.\n\n::: {directive}\n## The next section\n\nnever closed\n");
        let err = split_docs(&body).expect_err("a prose fence that cannot close is still refused");
        assert!(err.detail.contains("body line 3"), "names the opener: {}", err.detail);
        assert!(err.detail.contains("never closed"), "{}", err.detail);
        assert!(err.detail.contains(directive), "names the fence kind: {}", err.detail);
    }
}

#[test]
fn a_heading_inside_an_example_or_test_fence_still_refuses_immediately() {
    let err = split_docs("::: example\n# Title\nnapl status\n:::\n")
        .expect_err("nothing but directive content belongs in an example fence");
    assert!(err.detail.contains("body line 1"), "names the opener: {}", err.detail);
    assert!(err.detail.contains("never closed"), "{}", err.detail);

    let nested = "::: docs\nprose\n::: example\n# Title\n:::\n:::\n";
    let err = split_docs(nested).expect_err("the innermost open fence decides");
    assert!(err.detail.contains("body line 3"), "names the example opener: {}", err.detail);
}

#[test]
fn an_unclosed_docs_fence_refuses_at_the_end_of_the_body_naming_its_opener() {
    let body = "Prose.\n\n::: docs\n# Title\n\n## The next section\n\nnever closed\n";
    let err = split_docs(body).expect_err("a docs fence that cannot close is still refused");
    assert!(err.detail.contains("body line 3"), "names the opener: {}", err.detail);
    assert!(err.detail.contains("never closed"), "{}", err.detail);
    assert!(err.detail.contains("docs"), "names the fence kind: {}", err.detail);
}

#[test]
fn a_docs_fence_accepts_no_attributes_and_the_refusal_names_the_one_it_carried() {
    let body = "::: docs{title=\"Querying the store\"}\nprose\n:::\n";
    let err = parse_source("crates/base/base.napl", &prompt(body))
        .expect_err("a docs fence carries no metadata beside its prose");
    assert!(err.detail.contains("title"), "names the attribute: {}", err.detail);
    assert!(err.detail.contains("body line 1"), "names the fence line: {}", err.detail);

    split_docs(body).expect("the split itself is a fact about the bytes, not a judgment");
}

#[test]
fn attribute_spellings_are_equivalent_and_shorthands_accumulate() {
    let body = "::: x-tabs{a .one b=bare .two c=\"quoted\" #first d='single' #last}\nx\n:::\n";
    let split = split_docs(body).expect("the attribute block parses");
    let attrs = &split.docs[0].attrs;
    assert_eq!(attrs["a"], serde_json::json!(""), "a bare attribute is present and empty");
    assert_eq!(attrs["b"], serde_json::json!("bare"));
    assert_eq!(attrs["c"], serde_json::json!("quoted"));
    assert_eq!(attrs["d"], serde_json::json!("single"));
    assert_eq!(attrs["class"], serde_json::json!("one two"), "classes accumulate");
    assert_eq!(attrs["id"], serde_json::json!("last"), "the later id wins");
}

#[test]
fn the_extension_namespace_is_carried_and_an_unknown_name_is_still_refused() {
    let split = split_docs("::: x-tabs\nanything\n:::\n").expect("x- is the extension namespace");
    assert_eq!(split.docs[0].directive, "x-tabs");

    let err = split_docs("::: frobnicate\nx\n:::\n").expect_err("an unknown name is a compile error");
    assert!(err.detail.contains("unknown directive"), "{}", err.detail);
}

#[test]
fn a_fence_left_open_at_section_end_is_refused_naming_the_opening_line() {
    let body = "Prose.\n\n::: docs\nnever closed\n";
    let err = split_docs(body).expect_err("an unclosed fence is refused");
    assert!(err.detail.contains("body line 3"), "names the opener: {}", err.detail);
    assert!(err.detail.contains("never closed"), "{}", err.detail);

    let across = "::: docs\nopen\n\n## The next section\n";
    let err = split_docs(across).expect_err("a fence may not run past its section");
    assert!(err.detail.contains("body line 1"), "names the opener: {}", err.detail);
}

#[test]
fn an_invalid_directive_name_ending_in_a_hyphen_is_refused_naming_the_line() {
    let err = split_docs("Prose.\n\n:::x-\nbody\n:::\n").expect_err("a bare `x-` is not a name");
    assert!(err.detail.contains("body line 3"), "{}", err.detail);
    assert!(err.detail.contains("not a name"), "{}", err.detail);
}

#[test]
fn a_napl_code_block_inside_a_docs_fence_that_fails_check_is_refused_naming_the_block_line() {
    let body = "::: example\n```napl\nthis prompt has no frontmatter at all\n```\n:::\n";
    let err = parse_source("crates/base/base.napl", &prompt(body))
        .expect_err("a broken napl example cannot rot silently");
    assert!(err.detail.contains("body line 2"), "names the block: {}", err.detail);
    assert!(err.detail.contains("does not pass check"), "{}", err.detail);

    let good = "::: example\n```napl\n---\nmodule: shown\ndeps: []\ntargets: [rust]\n---\nOne sentence.\n```\n:::\n";
    parse_source("crates/base/base.napl", &prompt(good)).expect("a valid example passes");
}

#[test]
fn a_cli_line_inside_an_example_fence_must_parse_under_the_live_command_grammar() {
    let body = "::: example\n```sh\nnapl status --ghost\n```\n:::\n";
    let err = parse_source("crates/base/base.napl", &prompt(body))
        .expect_err("a ghost flag is not in the live grammar");
    assert!(err.detail.contains("--ghost"), "{}", err.detail);

    let good = "::: example\n```sh\nnapl q '.head'\nnapl status --module base\n```\n:::\n";
    parse_source("crates/base/base.napl", &prompt(good)).expect("live invocations pass");
}

#[test]
fn an_example_lang_attribute_selects_the_validator() {
    let body = "::: example{lang=\"napl\"}\nnapl status --module base\n:::\n";
    let err = parse_source("crates/base/base.napl", &prompt(body))
        .expect_err("the declared language selects the napl validator");
    assert!(
        err.detail.contains("does not pass check"),
        "judged as napl source, not as a CLI line: {}",
        err.detail
    );

    let cli = "::: example{lang=\"cli\"}\nnapl status --module base\n:::\n";
    parse_source("crates/base/base.napl", &prompt(cli))
        .expect("the same body under lang=cli is a live invocation");
}

#[test]
fn a_declared_lang_never_switches_off_a_validation_a_block_asked_for() {
    let body = "::: example{lang=\"cli\"}\nRun this, then read the prompt it writes:\n\n```napl\nthis prompt has no frontmatter at all\n```\n:::\n";
    let err = parse_source("crates/base/base.napl", &prompt(body))
        .expect_err("the block keeps the validator it named");
    assert!(
        err.detail.contains("does not pass check"),
        "the napl block was still checked: {}",
        err.detail
    );
    assert!(err.detail.contains("body line 4"), "names the block: {}", err.detail);

    let bare = "::: example{lang=\"napl\"}\n```\nthis prompt has no frontmatter at all\n```\n:::\n";
    let err = parse_source("crates/base/base.napl", &prompt(bare))
        .expect_err("an unannotated block defers to the declared lang");
    assert!(err.detail.contains("does not pass check"), "{}", err.detail);

    let blockless = "::: example{lang=\"napl\"}\nthis prompt has no frontmatter at all\n:::\n";
    let err = parse_source("crates/base/base.napl", &prompt(blockless))
        .expect_err("a block-less declared fence is judged whole");
    assert!(err.detail.contains("does not pass check"), "{}", err.detail);

    let carried = "::: example{lang=\"napl\"}\n```rust\nfn main() { not napl at all }\n```\n:::\n";
    parse_source("crates/base/base.napl", &prompt(carried))
        .expect("a rust block is carried without judgment");
}

#[test]
fn an_unknown_example_lang_is_refused_naming_the_line() {
    let body = "Prose.\n\n::: example{lang=\"rust\"}\nfn main() {}\n:::\n";
    let err = parse_source("crates/base/base.napl", &prompt(body))
        .expect_err("a validated vocabulary cannot carry an unvalidated discriminator");
    assert!(err.detail.contains("body line 3"), "names the line: {}", err.detail);
    assert!(err.detail.contains("\"rust\""), "names the lang: {}", err.detail);
    assert!(
        err.detail.contains("\"napl\"") && err.detail.contains("\"cli\""),
        "names the languages that exist: {}",
        err.detail
    );
}

/// A committed one-module workspace with a docs fence already in its prompt, the
/// baseline every docs-record case edits from.
fn committed_with_docs(label: &str) -> (common::Scratch, std::path::PathBuf) {
    let scratch = scratch(label);
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(ws.join(".napl")).unwrap();
    napl_source(&ws, "base", &[], "Expose a greeting.");
    let candidate = rust_candidate(&scratch, label, "base", "pub fn greet() {}\n");
    let map = "module: base\ntarget: rust\nentries:\n  - promptLines:\n      - 1\n      - 1\n    file: crates/base/src/api.rs\n    lines:\n      - 1\n      - 1\n    note: the api\n";
    let ok = commit_with_attribution(&scratch, &ws, "base", "base", &candidate, map);
    assert_eq!(ok.exit_code, 0, "{}", String::from_utf8_lossy(&ok.stdout));
    (scratch, ws)
}

const PROMPT_WITH_DOCS: &str = "---\nmodule: base\ndeps: []\ntargets: [rust]\n---\nExpose a greeting.\n\n::: docs\nThis is display prose nobody hashes.\n:::\n";

#[test]
fn a_docs_only_prompt_edit_stages_and_commits_as_a_docs_record() {
    let (_scratch, ws) = committed_with_docs("docs-record-install");
    let prompt_path = ws.join("crates/base/base.napl");
    let before = napl_json(&ws, &["status"]);
    let before_module = before["modules"][0].clone();
    let before_head = before["head"].as_str().unwrap().to_string();
    let before_doc = napl_json(&ws, &["q", "."]);

    write(&prompt_path, PROMPT_WITH_DOCS);

    let staged = napl_json(&ws, &["add", "crates/base/base.napl"]);
    assert_eq!(staged["outcome"], serde_json::json!("staged"), "{staged}");
    assert_eq!(staged["records"][0]["kind"], serde_json::json!("docs"), "{staged}");
    let record = staged["record"].as_str().expect("a single record is named").to_string();

    let installed = napl_json(&ws, &["commit", "--staged", &record]);
    assert_eq!(installed["outcome"], serde_json::json!("success"), "{installed}");
    assert_eq!(
        installed["kind"],
        serde_json::json!("docs-only"),
        "the transition says docs-only: {installed}"
    );
    assert_eq!(installed["installed"], serde_json::json!([]), "nothing installed");

    let after = napl_json(&ws, &["status"]);
    let after_module = after["modules"][0].clone();
    assert_ne!(after["head"].as_str().unwrap(), before_head, "the head moved");
    assert_eq!(after_module["inputKey"], before_module["inputKey"], "same inputKey");
    assert_eq!(after["pending"], serde_json::json!([]), "pending stays empty");
    assert_eq!(
        after_module["attribution"]["status"],
        serde_json::json!("fresh"),
        "attribution stays fresh"
    );
    let after_doc = napl_json(&ws, &["q", "."]);
    assert_eq!(
        after_doc["modules"][0]["sections"][0]["lines"],
        before_doc["modules"][0]["sections"][0]["lines"],
        "no endpoint moved"
    );
    assert!(
        installed["prompt"].as_str().is_some(),
        "the prompt object is named: {installed}"
    );
    assert_eq!(
        after_module["docsDrift"],
        serde_json::json!(false),
        "the recorded edit is no longer waiting: {after_module}"
    );

    let history = napl_json(&ws, &["q", "."])["history"]
        .as_array()
        .expect("history is a list")
        .clone();
    let last = history.last().expect("the docs transition is the newest entry");
    assert_eq!(last["outcome"], serde_json::json!("docs-only"), "{last}");
    assert_eq!(last["kind"], serde_json::json!("docs-only"), "{last}");
    assert_eq!(
        history[0]["outcome"],
        serde_json::json!("installed"),
        "an ordinary install still says installed: {}",
        history[0]
    );
}

#[test]
fn status_reports_docs_drift_so_a_clean_status_and_a_silent_teacher_agree() {
    let (_scratch, ws) = committed_with_docs("docs-record-status");
    let clean = napl_json(&ws, &["status"]);
    assert_eq!(clean["modules"][0]["docsDrift"], serde_json::json!(false));

    write(&ws.join("crates/base/base.napl"), PROMPT_WITH_DOCS);

    let drifted = napl_json(&ws, &["status"]);
    assert_eq!(
        drifted["modules"][0]["docsDrift"],
        serde_json::json!(true),
        "status sees what the teacher sees: {}",
        drifted["modules"][0]
    );
    assert_eq!(
        drifted["pending"],
        serde_json::json!([]),
        "and docs drift never makes a module pending"
    );
    assert_eq!(
        napl_json(&ws, &["status", "--module", "base"])["state"]["docsDrift"],
        serde_json::json!(true),
        "the single-module reading agrees"
    );
    assert_eq!(
        napl_json(&ws, &["commit"])["docsDriftedPrompts"]
            .as_array()
            .expect("the teacher lists it")
            .len(),
        1
    );
}

#[test]
fn a_second_docs_add_replaces_the_first_so_older_prose_can_never_win() {
    let (_scratch, ws) = committed_with_docs("docs-record-stacked");
    let prompt_path = ws.join("crates/base/base.napl");
    let first = "---\nmodule: base\ndeps: []\ntargets: [rust]\n---\nExpose a greeting.\n\n::: docs\nVersion one of the prose.\n:::\n";
    let second = "---\nmodule: base\ndeps: []\ntargets: [rust]\n---\nExpose a greeting.\n\n::: docs\nVersion two of the prose.\n:::\n";

    write(&prompt_path, first);
    let staged_first = napl_json(&ws, &["add", "crates/base/base.napl"]);
    let first_record = staged_first["record"].as_str().unwrap().to_string();
    write(&prompt_path, second);
    let staged_second = napl_json(&ws, &["add", "crates/base/base.napl"]);
    let second_record = staged_second["record"].as_str().unwrap().to_string();
    assert_ne!(first_record, second_record, "two edits, two record names");
    assert!(
        !ws.join(&first_record).exists(),
        "the superseded record is swept, so a bare commit cannot install it"
    );

    let payload = napl_json(&ws, &["commit"]);
    assert_eq!(payload["installed"], serde_json::json!(1), "exactly one record: {payload}");
    assert_eq!(
        std::fs::read_to_string(&prompt_path).unwrap(),
        second,
        "the working tree is untouched"
    );
    assert_eq!(
        napl_json(&ws, &["status"])["modules"][0]["docsDrift"],
        serde_json::json!(false),
        "and the newer prose is what landed"
    );
}

#[test]
fn a_module_add_supersedes_a_staged_docs_record_for_the_same_module() {
    let (_scratch, ws) = committed_with_docs("docs-record-superseded");
    write(&ws.join("crates/base/base.napl"), PROMPT_WITH_DOCS);
    let staged = napl_json(&ws, &["add", "crates/base/base.napl"]);
    let docs_record = staged["record"].as_str().unwrap().to_string();

    assert_eq!(napl(&ws, &["add", "--module", "base"]).exit_code, 0);
    assert!(
        !ws.join(&docs_record).exists(),
        "the module record superseded the docs record"
    );
    let landed = napl_json(&ws, &["commit"]);
    assert_eq!(landed["installed"], serde_json::json!(1), "one record, no race: {landed}");
    assert_eq!(
        napl_json(&ws, &["status"])["modules"][0]["docsDrift"],
        serde_json::json!(false),
        "and the prose landed with it"
    );
}

#[test]
fn a_docs_add_beside_a_staged_module_record_is_refused_as_already_carried() {
    let (_scratch, ws) = committed_with_docs("docs-record-already-carried");
    write(&ws.join("crates/base/base.napl"), PROMPT_WITH_DOCS);

    let module_record = napl_json(&ws, &["add", "--module", "base"])["record"]
        .as_str()
        .unwrap()
        .to_string();
    let refused = napl(&ws, &["add", "crates/base/base.napl"]);
    assert_ne!(refused.exit_code, 0, "the second door refuses");
    let payload: serde_json::Value = serde_json::from_slice(&refused.stdout).expect("JSON");
    assert_eq!(payload["reason"], serde_json::json!("already-carried"), "{payload}");
    assert_eq!(payload["record"], serde_json::json!(module_record), "{payload}");
    assert_eq!(
        payload["teaches"],
        serde_json::json!("napl add --module base"),
        "{payload}"
    );

    let landed = napl_json(&ws, &["commit"]);
    assert_eq!(landed["installed"], serde_json::json!(1), "{landed}");
    let after = napl_json(&ws, &["status"]);
    assert_eq!(after["pending"], serde_json::json!([]));
    assert_eq!(after["modules"][0]["docsDrift"], serde_json::json!(false));
    assert!(napl_json(&ws, &["commit"])["detail"]
        .as_str()
        .unwrap()
        .contains("nothing to install"));
}

#[test]
fn a_docs_record_whose_work_is_already_committed_resolves_instead_of_wedging() {
    let (scratch, ws) = committed_with_docs("docs-record-equivalence");
    write(&ws.join("crates/base/base.napl"), PROMPT_WITH_DOCS);
    let record = napl_json(&ws, &["add", "crates/base/base.napl"])["record"]
        .as_str()
        .unwrap()
        .to_string();
    let record_dir = ws.join(&record);

    let aside = scratch.root.join("aside");
    std::fs::create_dir_all(&aside).unwrap();
    for name in ["record.json", "prompt.napl"] {
        std::fs::copy(record_dir.join(name), aside.join(name)).unwrap();
    }
    assert_eq!(napl(&ws, &["add", "--module", "base"]).exit_code, 0);
    assert_eq!(napl_json(&ws, &["commit"])["installed"], serde_json::json!(1));
    std::fs::create_dir_all(&record_dir).unwrap();
    for name in ["record.json", "prompt.napl"] {
        std::fs::copy(aside.join(name), record_dir.join(name)).unwrap();
    }

    let head_before = napl_json(&ws, &["q", ".head"]);
    let payload = napl_json(&ws, &["commit", "--staged", &record]);
    assert_eq!(payload["outcome"], serde_json::json!("success"), "{payload}");
    assert_eq!(payload["alreadyRecorded"], serde_json::json!(true), "{payload}");
    assert_eq!(
        payload["semanticStatePublished"],
        serde_json::json!(false),
        "nothing was left to publish: {payload}"
    );
    assert_eq!(
        napl_json(&ws, &["q", ".head"]),
        head_before,
        "and the head did not move"
    );
    assert!(!record_dir.exists(), "the resolved record was swept");
    assert_eq!(
        napl_json(&ws, &["commit"])["installed"],
        serde_json::json!(0),
        "so a later bare commit finds nothing"
    );
}

#[test]
fn status_is_silent_for_docs_work_a_staged_record_already_carries() {
    let (_scratch, ws) = committed_with_docs("docs-record-staged-silence");
    write(&ws.join("crates/base/base.napl"), PROMPT_WITH_DOCS);
    assert_eq!(
        napl_json(&ws, &["status"])["modules"][0]["docsDrift"],
        serde_json::json!(true),
        "waiting before it is staged"
    );

    napl_json(&ws, &["add", "crates/base/base.napl"]);
    assert_eq!(
        napl_json(&ws, &["status"])["modules"][0]["docsDrift"],
        serde_json::json!(false),
        "staged work is staged, not waiting"
    );
    let teacher = napl_json(&ws, &["commit"]);
    assert_eq!(teacher["installed"], serde_json::json!(1), "it installs: {teacher}");
}

#[test]
fn a_module_record_installs_the_prompt_it_captured_not_a_later_edit() {
    let (_scratch, ws) = committed_with_docs("docs-record-staged-bytes");
    let prompt_path = ws.join("crates/base/base.napl");
    let staged_prose = PROMPT_WITH_DOCS;
    let later_prose = "---\nmodule: base\ndeps: []\ntargets: [rust]\n---\nExpose a greeting.\n\n::: docs\nProse written after the add.\n:::\n";

    write(&prompt_path, staged_prose);
    assert_eq!(napl(&ws, &["add", "--module", "base"]).exit_code, 0);
    write(&prompt_path, later_prose);
    assert_eq!(napl_json(&ws, &["commit"])["installed"], serde_json::json!(1));

    assert_eq!(
        napl_json(&ws, &["status"])["modules"][0]["docsDrift"],
        serde_json::json!(true),
        "the later edit is still waiting, not absorbed unjudged"
    );
    let listed = napl_json(&ws, &["commit"])["docsDriftedPrompts"]
        .as_array()
        .expect("the teacher names it")
        .clone();
    assert_eq!(listed.len(), 1, "{listed:?}");
}

#[test]
fn one_add_naming_a_prompt_and_its_code_reports_one_record_that_exists() {
    let (_scratch, ws) = committed_with_docs("docs-record-folded");
    write(&ws.join("crates/base/base.napl"), PROMPT_WITH_DOCS);
    write(
        &ws.join("crates/base/src/api.rs"),
        "pub fn greet() {}\npub fn farewell() {}\n",
    );

    let staged = napl_json(
        &ws,
        &["add", "crates/base/base.napl", "crates/base/src/api.rs"],
    );
    let records = staged["records"].as_array().expect("records is a list");
    assert_eq!(records.len(), 1, "one record, not two: {staged}");
    let record = staged["record"].as_str().expect("named at the top level").to_string();
    assert!(
        ws.join(&record).join("record.json").is_file(),
        "the reported record exists: {record}"
    );

    let installed = napl_json(&ws, &["commit", "--staged", &record]);
    assert_eq!(installed["outcome"], serde_json::json!("success"), "{installed}");
    let after = napl_json(&ws, &["status"]);
    assert_eq!(after["pending"], serde_json::json!([]));
    assert_eq!(
        after["modules"][0]["docsDrift"],
        serde_json::json!(false),
        "the prose landed with the code"
    );
}

#[test]
fn a_docs_record_names_its_base_and_fails_on_mismatch() {
    let (scratch, ws) = committed_with_docs("docs-record-base");
    write(&ws.join("crates/base/base.napl"), PROMPT_WITH_DOCS);
    let staged = napl_json(&ws, &["add", "crates/base/base.napl"]);
    let record = staged["record"].as_str().unwrap().to_string();
    let record_dir = ws.join(&record);
    assert!(
        !read(&record_dir.join("record.json")).contains("\"baseStateKey\":\"\""),
        "the record names the base it was drafted against"
    );

    let aside = scratch.root.join("aside");
    std::fs::create_dir_all(&aside).unwrap();
    for name in ["record.json", "prompt.napl"] {
        std::fs::copy(record_dir.join(name), aside.join(name)).unwrap();
    }
    write(
        &ws.join("crates/base/base.napl"),
        "---\nmodule: base\ndeps: []\ntargets: [rust]\n---\nExpose a greeting.\n\n::: docs\nProse a second agent wrote instead.\n:::\n",
    );
    assert_eq!(napl(&ws, &["add", "--module", "base"]).exit_code, 0);
    assert_eq!(napl_json(&ws, &["commit"])["installed"], serde_json::json!(1));

    std::fs::create_dir_all(&record_dir).unwrap();
    for name in ["record.json", "prompt.napl"] {
        std::fs::copy(aside.join(name), record_dir.join(name)).unwrap();
    }
    let result = napl(&ws, &["commit", "--staged", &record]);
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).expect("JSON");
    assert_eq!(
        payload["outcome"],
        serde_json::json!("write-conflict"),
        "a docs record whose base moved fails on mismatch rather than re-deriving: {payload}"
    );
    assert_eq!(
        payload["semanticStatePublished"],
        serde_json::json!(false),
        "and nothing semantic landed: {payload}"
    );
}

#[test]
fn a_frontmatter_edit_refuses_because_it_is_not_a_docs_edit() {
    let (_scratch, ws) = committed_with_docs("docs-record-frontmatter");
    write(
        &ws.join("crates/base/base.napl"),
        "---\nmodule: base\ndeps: []\nroots: [base]\ntargets: [rust]\n---\nExpose a greeting.\n\n::: docs\nProse.\n:::\n",
    );
    let result = napl(&ws, &["add", "crates/base/base.napl"]);
    assert_ne!(result.exit_code, 0, "frontmatter drift cannot ride the docs door");
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).expect("JSON");
    assert_eq!(payload["outcome"], serde_json::json!("invalid-candidate"), "{payload}");
    assert_eq!(
        payload["frontmatterLine"],
        serde_json::json!(4),
        "the line is a line of the file, the coordinate an author can act on: {payload}"
    );
    assert!(
        payload["detail"].as_str().unwrap().contains("file line 4"),
        "{payload}"
    );
    assert_eq!(
        payload["teaches"],
        serde_json::json!("napl add --module base"),
        "{payload}"
    );
    assert_eq!(
        napl_json(&ws, &["commit"])["docsDriftedPrompts"],
        serde_json::json!([]),
        "a frontmatter edit is not docs drift"
    );
    assert_eq!(
        napl_json(&ws, &["status"])["modules"][0]["docsDrift"],
        serde_json::json!(false)
    );
}

#[test]
fn add_of_a_prompt_path_with_semantic_drift_refuses_naming_the_first_semantic_line() {
    let (_scratch, ws) = committed_with_docs("docs-record-semantic-drift");
    write(
        &ws.join("crates/base/base.napl"),
        "---\nmodule: base\ndeps: []\ntargets: [rust]\n---\nExpose a farewell.\n\n::: docs\nProse.\n:::\n",
    );
    let result = napl(&ws, &["add", "crates/base/base.napl"]);
    assert_ne!(result.exit_code, 0, "semantic drift cannot ride the docs door");
    let payload: serde_json::Value = serde_json::from_slice(&result.stdout).expect("JSON");
    assert_eq!(payload["outcome"], serde_json::json!("invalid-candidate"), "{payload}");
    assert_eq!(payload["semanticLine"], serde_json::json!(1), "{payload}");
    assert_eq!(
        payload["teaches"],
        serde_json::json!("napl add --module base"),
        "{payload}"
    );
    assert!(
        payload["detail"].as_str().unwrap().contains("Expose a farewell."),
        "names the line that moved: {payload}"
    );
}

#[test]
fn a_bare_commit_names_docs_drifted_prompts_beside_the_add_that_records_them() {
    let (_scratch, ws) = committed_with_docs("docs-record-teacher");
    write(&ws.join("crates/base/base.napl"), PROMPT_WITH_DOCS);

    let payload = napl_json(&ws, &["commit"]);
    assert_eq!(payload["installed"], serde_json::json!(0), "{payload}");
    assert_eq!(payload["stagedRecords"], serde_json::json!(0), "{payload}");
    let listed = payload["docsDriftedPrompts"]
        .as_array()
        .expect("the teacher lists docs drift");
    assert_eq!(listed.len(), 1, "{payload}");
    assert_eq!(listed[0]["module"], serde_json::json!("base"));
    assert_eq!(
        listed[0]["addCommand"],
        serde_json::json!("napl add crates/base/base.napl"),
        "{payload}"
    );
}

#[test]
fn a_docs_only_edit_changes_prompt_bytes_but_no_key_pending_or_endpoint() {
    let scratch = scratch("docs-only-edit");
    let ws = scratch.root.join("ws");
    std::fs::create_dir_all(ws.join(".napl")).unwrap();
    napl_source(&ws, "base", &[], "Expose a greeting.");
    let candidate = rust_candidate(&scratch, "base", "base", "pub fn greet() {}\n");
    let map = "module: base\ntarget: rust\nentries:\n  - promptLines:\n      - 1\n      - 1\n    file: crates/base/src/api.rs\n    lines:\n      - 1\n      - 1\n    note: the api\n";
    let ok = commit_with_attribution(&scratch, &ws, "base", "base", &candidate, map);
    assert_eq!(ok.exit_code, 0, "{}", String::from_utf8_lossy(&ok.stdout));

    let module_of = |value: &serde_json::Value| -> serde_json::Value {
        value["modules"]
            .as_array()
            .expect("modules is a list")
            .iter()
            .find(|module| module["module"] == serde_json::json!("base") || module["name"] == serde_json::json!("base"))
            .cloned()
            .expect("base is present")
    };
    let before_status = module_of(&napl_json(&ws, &["status"]));
    let before_doc = module_of(&napl_json(&ws, &["q", "."]));
    let prompt_path = ws.join("crates/base/base.napl");
    let before_bytes = std::fs::read(&prompt_path).expect("the prompt is readable");

    write(
        &prompt_path,
        "---\nmodule: base\ndeps: []\ntargets: [rust]\n---\nExpose a greeting.\n\n::: docs\nThis is display prose nobody hashes.\n:::\n",
    );

    let after_status = module_of(&napl_json(&ws, &["status"]));
    let after_doc = module_of(&napl_json(&ws, &["q", "."]));
    assert_ne!(
        before_bytes,
        std::fs::read(&prompt_path).expect("the prompt is readable"),
        "the prompt bytes changed"
    );
    assert_eq!(
        after_status["inputKey"], before_status["inputKey"],
        "a docs-only edit never re-keys a module"
    );
    assert_eq!(after_status["pending"], serde_json::json!(false), "and never marks it pending");
    assert_eq!(
        after_status["attribution"]["status"],
        serde_json::json!("fresh"),
        "and never stales the attribution"
    );
    assert_eq!(
        after_doc["sections"][0]["lines"], before_doc["sections"][0]["lines"],
        "and moves no attribution endpoint"
    );
    assert_eq!(
        after_doc["sections"][0]["docs"],
        serde_json::json!([]),
        "the payload is display content the store has not been told about yet, so the committed document does not serve it: {}",
        after_doc["sections"][0]
    );
    let working = module_of(&napl_json(&ws, &["q", ".", "--working-tree"]));
    assert_eq!(
        working["sections"][0]["docs"][0]["directive"],
        serde_json::json!("docs"),
        "while the working-tree view serves the payload: {}",
        working["sections"][0]
    );
}

/// The prose the store records, and the prose only the working tree has seen.
/// Two spellings of one fence, so the two views are told apart by their words
/// rather than by a fence being present in one of them and absent in the other.
const PROMPT_DOCS_RECORDED: &str = "---\nmodule: base\ndeps: []\ntargets: [rust]\n---\nExpose a greeting.\n\n::: docs\nThe prose the store recorded.\n:::\n";
const PROMPT_DOCS_EDITED: &str = "---\nmodule: base\ndeps: []\ntargets: [rust]\n---\nExpose a greeting.\n\n::: docs\nThe prose only the working tree has seen.\n:::\n";

/// A committed workspace whose prompt object already carries a docs fence, the
/// baseline a divergence case edits away from.
fn committed_with_recorded_docs(label: &str) -> (common::Scratch, std::path::PathBuf) {
    let (scratch, ws) = committed_with_docs(label);
    write(&ws.join("crates/base/base.napl"), PROMPT_DOCS_RECORDED);
    let staged = napl_json(&ws, &["add", "crates/base/base.napl"]);
    let record = staged["record"].as_str().expect("a docs record is staged").to_string();
    let installed = napl_json(&ws, &["commit", "--staged", &record]);
    assert_eq!(installed["outcome"], serde_json::json!("success"), "{installed}");
    (scratch, ws)
}

/// The body of a module's preamble docs payload in one view of the document.
fn preamble_body(document: &serde_json::Value) -> String {
    document["modules"][0]["docs"][0]["body"]
        .as_str()
        .unwrap_or_else(|| panic!("the module serves a docs payload: {}", document["modules"][0]["docs"]))
        .to_string()
}

/// Every section's semantic endpoints, the shape a docs-only edit must leave
/// exactly where it found it.
fn section_lines(document: &serde_json::Value) -> Vec<serde_json::Value> {
    document["modules"][0]["sections"]
        .as_array()
        .expect("sections are a list")
        .iter()
        .map(|section| section["lines"].clone())
        .collect()
}

#[test]
fn the_committed_document_serves_the_docs_the_store_recorded_not_the_working_tree() {
    let (_scratch, ws) = committed_with_recorded_docs("committed-docs-divergence");
    write(&ws.join("crates/base/base.napl"), PROMPT_DOCS_EDITED);

    let committed = napl_json(&ws, &["q", "."]);
    let served = preamble_body(&committed);
    assert!(
        served.contains("The prose the store recorded."),
        "the committed document serves the recorded prose: {served:?}"
    );
    assert!(
        !served.contains("only the working tree"),
        "and an unrecorded docs edit does not exist to it: {served:?}"
    );

    let working = napl_json(&ws, &["q", ".", "--working-tree"]);
    let pending = preamble_body(&working);
    assert!(
        pending.contains("The prose only the working tree has seen."),
        "the working-tree view still reads the file on disk: {pending:?}"
    );

    assert_ne!(
        committed["modules"][0]["sections"][0]["docs"],
        working["modules"][0]["sections"][0]["docs"],
        "section payloads diverge with the module's"
    );
    let status = napl_json(&ws, &["status"]);
    assert_eq!(
        status["modules"][0]["docsDrift"],
        serde_json::json!(true),
        "the edit is waiting at the docs record, which is what drift means"
    );
    assert_eq!(status["pending"], serde_json::json!([]), "and it re-keys nothing");
}

#[test]
fn a_docs_only_commit_moves_the_committed_docs_and_nothing_else_in_the_module() {
    let (_scratch, ws) = committed_with_recorded_docs("committed-docs-move");
    let before_doc = napl_json(&ws, &["q", "."]);
    let before_status = napl_json(&ws, &["status"]);
    let before_lines = section_lines(&before_doc);

    write(&ws.join("crates/base/base.napl"), PROMPT_DOCS_EDITED);
    assert_eq!(
        napl_json(&ws, &["q", "."])["modules"][0]["docs"],
        before_doc["modules"][0]["docs"],
        "the unrecorded edit moves nothing"
    );

    let staged = napl_json(&ws, &["add", "crates/base/base.napl"]);
    let record = staged["record"].as_str().expect("a docs record is staged").to_string();
    let installed = napl_json(&ws, &["commit", "--staged", &record]);
    assert_eq!(installed["kind"], serde_json::json!("docs-only"), "{installed}");

    let after_doc = napl_json(&ws, &["q", "."]);
    let after_status = napl_json(&ws, &["status"]);
    assert!(
        preamble_body(&after_doc).contains("The prose only the working tree has seen."),
        "the record moved the committed prose"
    );
    assert_eq!(section_lines(&after_doc), before_lines, "no endpoint moved");
    assert_eq!(
        after_doc["modules"][0]["outline"], before_doc["modules"][0]["outline"],
        "the semantic body is the same body"
    );
    assert_eq!(
        after_status["modules"][0]["inputKey"], before_status["modules"][0]["inputKey"],
        "prose never re-keys a module"
    );
    assert_eq!(
        after_status["modules"][0]["docsDrift"],
        serde_json::json!(false),
        "and nothing is left waiting"
    );
    assert_ne!(after_doc["head"], before_doc["head"], "the head moved");
}

/// Point the module state's prompt object somewhere else, republishing the
/// state, the snapshot that names it, and the head that names the snapshot.
///
/// `None` forgets the prompt object entirely, which is a state recorded before
/// prompt objects existed: it names a module, an output tree, and an attribution,
/// and no baseline prompt at all. Passing bytes installs them as the committed
/// prompt without asking the commit door's opinion of them, which is the only way
/// to hold bytes the door would have judged differently than it does today.
/// Nothing else about the store changes either way.
fn repoint_the_prompt_object(ws: &std::path::Path, text: Option<&str>) {
    use napl::store_view::ObjectSource;
    use napl_store::store_hash::ObjectKind;

    let store = napl::disk::open(ws);
    let head = store.head().expect("the head is readable").expect("a committed head");
    let snapshot = napl::store_view::get_json(&store, &head, ObjectKind::Snapshot)
        .expect("the head names a snapshot");

    let state_name = snapshot["states"][0]["state"].as_str().expect("one state").to_string();
    let state = napl::objects::read_module_state(&store, &state_name).expect("the state parses");
    assert!(state.prompt.is_some(), "the fixture starts with a prompt object");
    let prompt = text.map(|text| {
        napl::disk::publish(&store, ObjectKind::Blob, text.as_bytes(), "test")
            .expect("the prompt blob publishes")
    });
    let stripped = napl::objects::ModuleState { prompt, ..state };
    let state_json = napl::objects::module_state_json(&stripped);
    let (new_state, state_bytes) = napl::canon::hash_json(ObjectKind::ModuleState, &state_json);
    napl::disk::publish(&store, ObjectKind::ModuleState, &state_bytes, "test")
        .expect("the state publishes");

    let mut next = snapshot.clone();
    next["states"][0]["state"] = serde_json::json!(new_state);
    let (new_head, snapshot_bytes) = napl::canon::hash_json(ObjectKind::Snapshot, &next);
    napl::disk::publish(&store, ObjectKind::Snapshot, &snapshot_bytes, "test")
        .expect("the snapshot publishes");
    napl::disk::compare_and_set_head(&store, Some(&head), &new_head).expect("the head moves");
}

#[test]
fn a_state_without_a_prompt_baseline_serves_empty_docs_rather_than_guessing() {
    let (_scratch, ws) = committed_with_recorded_docs("committed-docs-no-baseline");
    repoint_the_prompt_object(&ws, None);

    let committed = napl_json(&ws, &["q", "."]);
    assert_eq!(
        committed["modules"][0]["docs"],
        serde_json::json!([]),
        "no baseline, no docs: {}", committed["modules"][0]
    );
    for section in committed["modules"][0]["sections"].as_array().expect("sections are a list") {
        assert_eq!(
            section["docs"],
            serde_json::json!([]),
            "and no section guesses either: {section}"
        );
    }

    let working = napl_json(&ws, &["q", ".", "--working-tree"]);
    assert!(
        preamble_body(&working).contains("The prose the store recorded."),
        "while the working-tree view still reads the file on disk"
    );
}

/// A committed prompt carrying an example fence the door would refuse today.
///
/// `lang="rust"` is not one of the example languages the current grammar knows,
/// so `napl check` and `napl add` both reject these bytes on sight. That is
/// exactly the shape a flag rename leaves behind: bytes the door accepted when
/// they were recorded and would not accept now.
const PROMPT_WITH_A_LANG_THE_DOOR_NO_LONGER_KNOWS: &str = "---\nmodule: base\ndeps: []\ntargets: [rust]\n---\nExpose a greeting.\n\n::: docs\nThe prose the store recorded.\n:::\n\n::: example{lang=\"rust\"}\nfn main() {}\n:::\n";

#[test]
fn committed_docs_are_split_not_re_judged_so_a_moved_grammar_erases_no_prose() {
    let (_scratch, ws) = committed_with_recorded_docs("committed-docs-moved-grammar");

    write(&ws.join("crates/base/base.napl"), PROMPT_WITH_A_LANG_THE_DOOR_NO_LONGER_KNOWS);
    let refused = napl(&ws, &["check", "crates/base/base.napl"]);
    let checked: serde_json::Value =
        serde_json::from_slice(&refused.stdout).expect("check emits JSON");
    assert_eq!(checked["valid"], serde_json::json!(false), "the door refuses them: {checked}");
    assert!(
        checked["findings"][0]["detail"].as_str().expect("a finding").contains("lang=\"rust\""),
        "for the reason the case is about: {checked}"
    );

    write(&ws.join("crates/base/base.napl"), PROMPT_DOCS_RECORDED);
    repoint_the_prompt_object(&ws, Some(PROMPT_WITH_A_LANG_THE_DOOR_NO_LONGER_KNOWS));

    let committed = napl_json(&ws, &["q", "."]);
    assert!(
        preamble_body(&committed).contains("The prose the store recorded."),
        "the reader splits fences and never re-runs the door's validation: {}",
        committed["modules"][0]["docs"]
    );
    let directives: Vec<serde_json::Value> = committed["modules"][0]["sections"]
        .as_array()
        .expect("sections are a list")
        .iter()
        .flat_map(|section| section["docs"].as_array().cloned().unwrap_or_default())
        .map(|fence| fence["directive"].clone())
        .collect();
    assert!(
        directives.contains(&serde_json::json!("example")),
        "including the very fence the door would refuse: {directives:?}"
    );
}

/// A preamble that says what it is in markdown: a heading and the paragraph
/// under it, which is where the display title and the description now come from.
const PROMPT_PREAMBLE_MARKDOWN: &str = "---\nmodule: base\ndeps: []\ntargets: [rust]\n---\n::: docs\n# Reading the store\n\nOne verb reads everything.\n:::\n\nExpose a greeting.\n";

#[test]
fn the_preamble_title_and_description_come_from_its_markdown() {
    let (_scratch, ws) = committed_with_docs("preamble-markdown-metadata");
    write(&ws.join("crates/base/base.napl"), PROMPT_PREAMBLE_MARKDOWN);
    let staged = napl_json(&ws, &["add", "crates/base/base.napl"]);
    let record = staged["record"].as_str().expect("a docs record is staged").to_string();
    let installed = napl_json(&ws, &["commit", "--staged", &record]);
    assert_eq!(installed["outcome"], serde_json::json!("success"), "{installed}");

    let envelope = napl_json(&ws, &["q", ".", "--output=markdown"]);
    let module = &envelope["modules"][0];
    assert_eq!(module["title"], serde_json::json!("Reading the store"));
    assert_eq!(module["description"], serde_json::json!("One verb reads everything."));

    let document = napl_json(&ws, &["q", "."]);
    assert_eq!(
        document["modules"][0]["docs"][0]["attrs"],
        serde_json::json!({}),
        "and no attribute says either of them: {}",
        document["modules"][0]["docs"][0]
    );
}
