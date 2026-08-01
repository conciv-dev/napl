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
fn a_same_count_example_fence_inside_a_docs_fence_rides_verbatim_in_one_payload() {
    let body = "::: docs\nprose\n::: example\nnapl status\n:::\n:::\n";
    let split = split_docs(body).expect("same-count nesting is legal");
    assert_eq!(split.docs.len(), 1, "only the top-level fence carries a payload");
    assert_eq!(split.docs[0].directive, "docs");
    assert_eq!(
        split.docs[0].body, "prose\n::: example\nnapl status\n:::\n",
        "the inner fence rides verbatim, unparsed"
    );
    assert_eq!(split.semantic, "", "the whole body was display content");
}

#[test]
fn a_four_colon_docs_fence_closes_around_a_three_colon_example_per_remark() {
    let body = "::::docs\nprose\n:::example{name=\"read the head\"}\nnapl q '.head'\n:::\n::::\n";
    let split = split_docs(body).expect("more colons outside is the remark spelling");
    assert_eq!(split.docs.len(), 1);
    assert_eq!(split.docs[0].directive, "docs");
    assert_eq!(split.docs[0].line_start, 1);
    assert_eq!(split.docs[0].line_end, 6);
    assert!(
        split.docs[0].body.contains(":::example{name=\"read the head\"}"),
        "the inner fence rides verbatim: {}",
        split.docs[0].body
    );
}

#[test]
fn attribute_spellings_are_equivalent_and_shorthands_accumulate() {
    let body = "::: docs{a .one b=bare .two c=\"quoted\" #first d='single' #last}\nx\n:::\n";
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
    // The body reads like a CLI invocation, and under the inspection heuristic an
    // unlabelled block would be judged as one. `lang="napl"` says what it is, so
    // the napl validator judges it and refuses it as prompt source.
    let body = "::: example{lang=\"napl\"}\nnapl status --module base\n:::\n";
    let err = parse_source("crates/base/base.napl", &prompt(body))
        .expect_err("the declared language selects the napl validator");
    assert!(
        err.detail.contains("does not pass check"),
        "judged as napl source, not as a CLI line: {}",
        err.detail
    );

    // The same bytes under `lang="cli"` are a live invocation and pass.
    let cli = "::: example{lang=\"cli\"}\nnapl status --module base\n:::\n";
    parse_source("crates/base/base.napl", &prompt(cli))
        .expect("the same body under lang=cli is a live invocation");
}

#[test]
fn a_declared_lang_never_switches_off_a_validation_a_block_asked_for() {
    // A `napl` block inside a fence that declares `lang="cli"` keeps the napl
    // validator its own info string named. Routing it into the CLI branch would
    // pass vacuously and let the block rot.
    let body = "::: example{lang=\"cli\"}\nRun this, then read the prompt it writes:\n\n```napl\nthis prompt has no frontmatter at all\n```\n:::\n";
    let err = parse_source("crates/base/base.napl", &prompt(body))
        .expect_err("the block keeps the validator it named");
    assert!(
        err.detail.contains("does not pass check"),
        "the napl block was still checked: {}",
        err.detail
    );
    assert!(err.detail.contains("body line 4"), "names the block: {}", err.detail);

    // The declared lang still covers content that annotates nothing: a bare
    // block inside a `lang="napl"` fence is prompt source.
    let bare = "::: example{lang=\"napl\"}\n```\nthis prompt has no frontmatter at all\n```\n:::\n";
    let err = parse_source("crates/base/base.napl", &prompt(bare))
        .expect_err("an unannotated block defers to the declared lang");
    assert!(err.detail.contains("does not pass check"), "{}", err.detail);

    // And so does a fence that carries no code block at all: the body is then
    // the block, judged whole.
    let blockless = "::: example{lang=\"napl\"}\nthis prompt has no frontmatter at all\n:::\n";
    let err = parse_source("crates/base/base.napl", &prompt(blockless))
        .expect_err("a block-less declared fence is judged whole");
    assert!(err.detail.contains("does not pass check"), "{}", err.detail);

    // A block naming a language the toolchain does not judge keeps that answer,
    // whatever the fence declared.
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

    // The history says docs-only, so a reader scanning outcomes never confuses
    // prose with semantics.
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
    // The teacher agrees, which is the promise the two share.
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

    // The module door carries the same prompt with it, so it replaces the docs
    // record rather than racing it for the head.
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

    // The module door first. Its record already carries this prompt, so the
    // docs door has nothing to add and says so instead of staging a second
    // record that could only lose a race.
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

    // And the staging area is not wedged: the one record commits, the prose
    // lands with it, and nothing is left waiting.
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

    // Set it aside and land the same prose through the module door, then put it
    // back: this is the shape any stale docs record has after its work reached
    // the store by another path.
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
    // The edit lands between add and commit. Commit reads the staged bytes,
    // never the source files, so it installs what was staged.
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

    // The module record carries the prompt, docs fences included, so naming both
    // in one invocation is one record and not two.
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

    // And the path it handed back is one `commit --staged` accepts.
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

    // Set the record aside, then move the module's state out from under it with
    // different prose: a second agent committing the same module while this
    // record sits staged is exactly the race the named base exists to catch, and
    // the prose differs so the equivalence answer cannot apply.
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
    // And the teacher never advertises it as docs drift.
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
        after_doc["sections"][0]["docs"][0]["directive"],
        serde_json::json!("docs"),
        "while the payload is served: {}",
        after_doc["sections"][0]
    );
}
