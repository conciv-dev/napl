//! The module-name rule: any non-empty single-line scalar, and the reversible
//! segment encoding every record path and store key goes through.

use napl::attribution::{parse, to_yaml, Attribution, Entry};
use napl::error::OutcomeCode;
use napl::paths::{decode_name, encode_name};
use napl::source::parse_source;

fn source_text(module: &str) -> String {
    format!("---\nmodule: \"{module}\"\ndeps: []\ntargets: [rust]\n---\nbody\n")
}

#[test]
fn a_non_identifier_module_name_is_accepted() {
    for name in ["todo-app", "Todo.App", "café", "a b"] {
        let parsed = parse_source("crates/x/x.napl", &source_text(name))
            .expect("a non-empty single-line name parses");
        assert_eq!(parsed.module, name);
    }
}

#[test]
fn an_empty_module_name_is_rejected_as_mapping_integrity() {
    let text = "---\nmodule: \"\"\ndeps: []\ntargets: [rust]\n---\nbody\n";
    let err = parse_source("crates/x/x.napl", text).expect_err("an empty name is refused");
    assert_eq!(err.code, OutcomeCode::MappingIntegrity);
}

#[test]
fn deps_entries_and_declared_roots_accept_the_same_names_as_the_module_rule() {
    let text = concat!(
        "---\n",
        "module: \"todo-app\"\n",
        "deps: [\"a-b\"]\n",
        "roots: [\"x.y\"]\n",
        "targets: [rust]\n",
        "---\n",
        "body\n"
    );
    let parsed = parse_source("crates/todo-app/todo-app.napl", text)
        .expect("deps and roots accept the module rule's names");
    assert_eq!(parsed.module, "todo-app");
    assert_eq!(parsed.deps, vec!["a-b".to_string()]);
    assert_eq!(parsed.roots, Some(vec!["x.y".to_string()]));
}

#[test]
fn the_name_encoding_is_injective_reversible_and_never_traverses() {
    let names = ["todo-app", "a/b", "..", ".", "café", "a b", "%2E", "a\\b"];
    let mut segments: Vec<String> = Vec::new();
    for name in names {
        let segment = encode_name(name);
        assert_eq!(decode_name(&segment).as_deref(), Some(name));
        assert!(!segment.is_empty());
        assert!(!segment.contains('/'));
        assert!(!segment.contains('\\'));
        assert_ne!(segment, ".");
        assert_ne!(segment, "..");
        segments.push(segment);
    }
    let mut unique = segments.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), segments.len());
    assert_eq!(encode_name("todo-app"), "todo-app");
}

#[test]
fn a_name_with_yaml_metacharacters_is_written_quoted_and_reparses_identically() {
    let name = "a: {b} #c";
    let record = Attribution {
        module: name.to_string(),
        target: "rust".to_string(),
        stale: false,
        entries: vec![Entry {
            prompt_start: 1,
            prompt_end: 2,
            file: Some("crates/x/src/x.rs".to_string()),
            line_start: 1,
            line_end: 3,
            note: "a note".to_string(),
            ..Default::default()
        }],
    };
    let yaml = String::from_utf8(to_yaml(&record)).expect("the view is utf-8");
    assert!(yaml.starts_with("module: \"a: {b} #c\"\n"));
    let reparsed = parse(&yaml).expect("the view reparses");
    assert_eq!(reparsed.module, name);
    assert_eq!(reparsed, record);
}
