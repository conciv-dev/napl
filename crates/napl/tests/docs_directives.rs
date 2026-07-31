//! The docs directive family: the fence grammar, the semantic-body exclusion,
//! and example validation. These prove the vectors the napl prompt pins for the
//! docs directive.

mod common;

use common::{commit_with_attribution, napl_json, napl_source, rust_candidate, scratch, write};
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
