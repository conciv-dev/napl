//! Blame, diff, lint, cost, and the maintenance planners.

mod pure;

use std::collections::{BTreeMap, BTreeSet};

use pure::{source, source_with_roots, MemStore};
use napl::blame::{blame, blame_json, Revision};
use napl::canon::canonical_bytes;
use napl::cost::{cost_report, line_from_reported, UNKNOWN};
use napl::error::OutcomeCode;
use napl::graph::{build_graph, dependents_of, reachable_from};
use napl::lint::{is_auto_fixable, lint, Analysis, Finding, LintInput};
use napl::maintenance::{
    fsck, plan_restore, plan_sweep, FileFact, FsckFinding, RestorePlan, RestoreStep,
};
use napl::receipt::{normalize_reported, UNAVAILABLE};
use napl::source::{normalize_body, parse_source, rewrite_deps};
use napl::target::{builtin_target, derive_lib_projection};
use napl::textdiff::{render_drift, render_patch};
use napl_store::store_hash::ObjectKind;
use serde_json::json;

// ---------------------------------------------------------------- source

#[test]
fn a_body_normalizes_to_lf_with_one_trailing_newline() {
    assert_eq!(normalize_body("a  \r\nb\t\n\n\n"), "a\nb\n");
    assert_eq!(normalize_body("\n\n"), "");
}

#[test]
fn frontmatter_parses_flow_and_block_sequences_alike() {
    let flow = parse_source("a.napl", "---\nmodule: a\ndeps: [b, c]\ntargets: [rust]\n---\nx\n")
        .unwrap();
    let block = parse_source(
        "a.napl",
        "---\nmodule: a\ndeps:\n  - c\n  - b\ntargets:\n  - rust\n---\nx\n",
    )
    .unwrap();
    assert_eq!(flow.deps, vec!["b", "c"]);
    assert_eq!(flow.deps, block.deps);
    assert_eq!(flow.normalized_source_hash, block.normalized_source_hash);
}

#[test]
fn a_tests_block_records_each_vectors_name() {
    let parsed = parse_source(
        "a.napl",
        "---\nmodule: a\ndeps: []\ntargets: [rust]\ntests:\n  - name: first vector\n    given: { x: 1 }\n  - name: second vector\n---\nbody\n",
    )
    .unwrap();
    assert_eq!(parsed.tests, vec!["first vector", "second vector"]);
}

#[test]
fn roots_are_absent_unless_declared() {
    let without = source("a", &[], "x");
    let with = source_with_roots("a", &[], &["a"], "x");
    assert_eq!(without.roots, None);
    assert_eq!(with.roots, Some(vec!["a".to_string()]));
}

#[test]
fn an_unknown_frontmatter_key_is_rejected() {
    let error = parse_source(
        "a.napl",
        "---\nmodule: a\ntargets: [rust]\nbogus: 1\n---\nx\n",
    )
    .unwrap_err();
    assert_eq!(error.code, OutcomeCode::MappingIntegrity);
}

#[test]
fn a_self_dependency_is_rejected() {
    let error = parse_source(
        "a.napl",
        "---\nmodule: a\ndeps: [a]\ntargets: [rust]\n---\nx\n",
    )
    .unwrap_err();
    assert!(error.detail.contains("depends on itself"));
}

#[test]
fn rewriting_deps_edits_one_line_and_removes_none() {
    let original = "---\nmodule: a\ndeps: [b, c]\ntargets: [rust]\n---\nbody\n";
    let rewritten = rewrite_deps(original, &["b".to_string()]).unwrap();
    assert_eq!(
        rewritten,
        "---\nmodule: a\ndeps: [b]\ntargets: [rust]\n---\nbody\n"
    );
    assert_eq!(
        original.split('\n').count(),
        rewritten.split('\n').count(),
        "the fix must never remove a line"
    );
}

// ----------------------------------------------------------------- graph

#[test]
fn reachability_runs_only_over_declared_edges() {
    let target = builtin_target("rust").unwrap();
    let sources = vec![
        source("main_module", &["used"], "m"),
        source("used", &[], "u"),
        source("orphan", &[], "o"),
    ];
    let graph = build_graph(&sources, &target).unwrap();
    let live = reachable_from(&graph, &["main_module".to_string()]);
    assert!(live.contains("main_module") && live.contains("used"));
    assert!(!live.contains("orphan"));
    assert_eq!(
        dependents_of(&graph, "used"),
        ["main_module".to_string()].into_iter().collect()
    );
}

// ----------------------------------------------------------- projections

#[test]
fn the_crate_lib_projection_is_order_free_over_its_inputs() {
    let target = builtin_target("rust").unwrap();
    let files_ab = vec![
        "crates/base/src/a.rs".to_string(),
        "crates/base/src/b.rs".to_string(),
    ];
    let files_ba = vec![
        "crates/base/src/b.rs".to_string(),
        "crates/base/src/a.rs".to_string(),
    ];
    let (path, ab) = derive_lib_projection(&target, "crates/base", &files_ab, &[]);
    let (_, ba) = derive_lib_projection(&target, "crates/base", &files_ba, &[]);
    assert_eq!(path, "crates/base/src/lib.rs");
    assert_eq!(ab, ba, "member order must not reach the bytes");
    let text = String::from_utf8(ab).unwrap();
    assert!(text.contains("pub mod a;"));
    assert!(text.contains("pub mod b;"));
}

// ----------------------------------------------------------------- diff

#[test]
fn a_patch_is_empty_when_nothing_drifted() {
    assert_eq!(render_patch("a/src/lib.rs", "same\n", "same\n"), "");
}

#[test]
fn a_patch_is_canonical_and_byte_stable() {
    let old = "one\ntwo\nthree\n";
    let new = "one\ntwo changed\nthree\n";
    let first = render_patch("a/src/lib.rs", old, new);
    assert_eq!(first, render_patch("a/src/lib.rs", old, new));
    assert_eq!(
        first,
        "--- a/a/src/lib.rs\n+++ b/a/src/lib.rs\n@@ -1,3 +1,3 @@\n one\n-two\n+two changed\n three\n"
    );
}

#[test]
fn drift_renders_every_changed_path_in_path_order() {
    let committed: BTreeMap<String, String> = [
        ("b/src/lib.rs".to_string(), "b\n".to_string()),
        ("a/src/lib.rs".to_string(), "a\n".to_string()),
    ]
    .into();
    let working: BTreeMap<String, String> = [
        ("b/src/lib.rs".to_string(), "b touched\n".to_string()),
        ("a/src/lib.rs".to_string(), "a touched\n".to_string()),
    ]
    .into();
    let patch = render_drift(&committed, &working);
    assert!(!patch.is_empty());
    assert!(patch.find("a/src/lib.rs").unwrap() < patch.find("b/src/lib.rs").unwrap());
    assert_eq!(patch, render_drift(&committed, &working));
}

// ---------------------------------------------------------------- blame

#[test]
fn surviving_lines_trace_through_accepted_patches() {
    let lines = blame(&[
        Revision {
            transition: "t1".to_string(),
            content: "one\ntwo\nthree\n".to_string(),
        },
        Revision {
            transition: "t2".to_string(),
            content: "one\ntwo patched\nthree\n".to_string(),
        },
    ]);
    let owners: Vec<&str> = lines.iter().map(|l| l.transition.as_str()).collect();
    assert_eq!(owners, vec!["t1", "t2", "t1"]);
    assert_eq!(lines[1].line, 2);
}

#[test]
fn a_whole_file_rewrite_blames_the_rewriting_transition() {
    let lines = blame(&[
        Revision {
            transition: "t1".to_string(),
            content: "one\ntwo\nthree\n".to_string(),
        },
        Revision {
            transition: "t2".to_string(),
            content: "one\ntwo patched\nthree\n".to_string(),
        },
        Revision {
            transition: "t3".to_string(),
            content: "alpha\nbeta\ngamma\n".to_string(),
        },
    ]);
    assert!(lines.iter().all(|l| l.transition == "t3"));
    assert_eq!(lines.len(), 3);
}

#[test]
fn a_blame_report_is_byte_stable() {
    let revisions = [Revision {
        transition: "t1".to_string(),
        content: "one\n".to_string(),
    }];
    let report = blame_json("a/src/lib.rs", &blame(&revisions));
    assert_eq!(canonical_bytes(&report), canonical_bytes(&report));
}

// ----------------------------------------------------------------- lint

fn lint_input(roots: Option<Vec<String>>) -> LintInput {
    LintInput {
        roots,
        committed_input_keys: BTreeMap::new(),
        current_input_keys: BTreeMap::new(),
        referenced_names: BTreeMap::new(),
        surface_names: BTreeMap::new(),
    }
}

#[test]
fn the_unreachable_analysis_refuses_without_declared_roots() {
    let target = builtin_target("rust").unwrap();
    let graph = build_graph(
        &[source("main_module", &[], "m"), source("orphan", &[], "o")],
        &target,
    )
    .unwrap();
    let report = lint(&graph, &lint_input(None));
    assert_eq!(report.unreachable_analysis, Analysis::Refused);
    assert!(!report
        .findings
        .iter()
        .any(|f| matches!(f, Finding::UnreachableModule { .. })));
}

#[test]
fn declared_roots_yield_an_unreachable_proposal_with_a_cascade_preview() {
    let target = builtin_target("rust").unwrap();
    let graph = build_graph(
        &[
            source("main_module", &[], "m"),
            source("orphan", &[], "o"),
            source("orphan_user", &["orphan"], "u"),
        ],
        &target,
    )
    .unwrap();
    let report = lint(&graph, &lint_input(Some(vec!["main_module".to_string()])));
    assert_eq!(report.unreachable_analysis, Analysis::Performed);
    let orphan = report
        .findings
        .iter()
        .find(|f| matches!(f, Finding::UnreachableModule { module, .. } if module == "orphan"))
        .expect("orphan is reported");
    let Finding::UnreachableModule { cascade, .. } = orphan else {
        unreachable!()
    };
    assert_eq!(cascade, &vec!["orphan_user".to_string()]);
    // A proposal, never an application.
    assert!(!is_auto_fixable(orphan));
    assert_eq!(
        napl::lint::finding_json(orphan)["autoFixable"],
        json!(false)
    );
}

#[test]
fn an_unreferenced_declared_dependency_is_the_one_auto_fixable_finding() {
    let target = builtin_target("rust").unwrap();
    let graph = build_graph(
        &[source("used", &[], "u"), source("holder", &["used"], "h")],
        &target,
    )
    .unwrap();
    let mut input = lint_input(None);
    input.surface_names.insert(
        "used".to_string(),
        ["exported_thing".to_string()].into_iter().collect(),
    );
    input.referenced_names.insert(
        "holder".to_string(),
        ["something_else".to_string()].into_iter().collect(),
    );
    let report = lint(&graph, &input);
    let finding = report
        .findings
        .iter()
        .find(|f| matches!(f, Finding::UnusedDependency { .. }))
        .expect("the unused dependency is reported");
    assert!(is_auto_fixable(finding));
    assert_eq!(
        report
            .findings
            .iter()
            .filter(|f| is_auto_fixable(f))
            .count(),
        1
    );
}

#[test]
fn a_referenced_dependency_is_not_reported() {
    let target = builtin_target("rust").unwrap();
    let graph = build_graph(
        &[source("used", &[], "u"), source("holder", &["used"], "h")],
        &target,
    )
    .unwrap();
    let mut input = lint_input(None);
    input.surface_names.insert(
        "used".to_string(),
        ["exported_thing".to_string()].into_iter().collect(),
    );
    input.referenced_names.insert(
        "holder".to_string(),
        ["exported_thing".to_string()].into_iter().collect(),
    );
    let report = lint(&graph, &input);
    assert!(!report
        .findings
        .iter()
        .any(|f| matches!(f, Finding::UnusedDependency { .. })));
}

#[test]
fn an_unconsumed_surface_entry_is_diagnosis_only() {
    let target = builtin_target("rust").unwrap();
    let graph = build_graph(&[source("lonely", &[], "l")], &target).unwrap();
    let mut input = lint_input(None);
    input.surface_names.insert(
        "lonely".to_string(),
        ["nobody_calls_me".to_string()].into_iter().collect(),
    );
    let report = lint(&graph, &input);
    let finding = report
        .findings
        .iter()
        .find(|f| matches!(f, Finding::UnconsumedSurfaceEntry { .. }))
        .expect("the unconsumed entry is reported");
    assert!(!is_auto_fixable(finding));
}

#[test]
fn a_moved_input_key_is_reported_as_module_staleness() {
    let target = builtin_target("rust").unwrap();
    let graph = build_graph(&[source("m", &[], "x")], &target).unwrap();
    let mut input = lint_input(None);
    input
        .committed_input_keys
        .insert("m".to_string(), Some("old".to_string()));
    input
        .current_input_keys
        .insert("m".to_string(), "new".to_string());
    let report = lint(&graph, &input);
    assert!(report
        .findings
        .contains(&Finding::StaleModule { module: "m".into() }));
}

// ----------------------------------------------------------------- cost

#[test]
fn a_cost_report_is_byte_identical_across_runs() {
    let known = line_from_reported(
        "r1",
        "base",
        &normalize_reported(&json!({
            "usage": { "input": 1000, "model": "claude-opus-4-8", "output": 100 }
        })),
    )
    .unwrap();
    let first = cost_report(std::slice::from_ref(&known));
    let second = cost_report(&[known]);
    assert_eq!(canonical_bytes(&first), canonical_bytes(&second));
}

#[test]
fn an_unknown_model_costs_unknown_never_zero() {
    let line = line_from_reported(
        "r1",
        "base",
        &normalize_reported(&json!({
            "usage": { "input": 1000, "model": "some-other-model", "output": 100 }
        })),
    )
    .unwrap();
    assert_eq!(line.cost_usd, None);
    let report = cost_report(&[line]);
    assert_eq!(report["lines"][0]["costUsd"], json!(UNKNOWN));
    assert_eq!(report["totals"]["unknownModelLines"], json!(1));
    assert_eq!(report["totals"]["pricedUsd"], json!("0"));
}

#[test]
fn an_absent_usage_block_reads_as_unavailable() {
    let line = line_from_reported("r1", "base", &normalize_reported(&json!({}))).unwrap();
    assert_eq!(line.model, None);
    let report = cost_report(&[line]);
    assert_eq!(report["lines"][0]["costUsd"], json!(UNAVAILABLE));
    assert_eq!(report["lines"][0]["tokens"], json!(UNAVAILABLE));
    assert_eq!(report["totals"]["unavailableLines"], json!(1));
}

#[test]
fn a_known_model_is_priced_from_the_pinned_table() {
    let line = line_from_reported(
        "r1",
        "base",
        &normalize_reported(&json!({
            "usage": { "input": 1_000_000, "model": "claude-opus-4-8", "output": 0 }
        })),
    )
    .unwrap();
    assert_eq!(line.cost_usd.as_deref(), Some("15"));
    let report = cost_report(&[line]);
    assert_eq!(report["totals"]["pricedUsd"], json!("15"));
    assert_eq!(report["pricing"]["source"], json!("napl-store"));
}

#[test]
fn a_usage_block_missing_its_counts_is_an_invalid_receipt() {
    let error = line_from_reported(
        "r1",
        "base",
        &normalize_reported(&json!({ "usage": { "model": "claude-opus-4-8" } })),
    )
    .unwrap_err();
    assert_eq!(error.code, OutcomeCode::InvalidReceipt);
}

// ---------------------------------------------------------- maintenance

#[test]
fn a_sweep_is_the_complement_of_reachability() {
    let all: BTreeSet<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
    let reachable: BTreeSet<String> = ["a"].iter().map(|s| s.to_string()).collect();
    assert_eq!(plan_sweep(&all, &reachable), vec!["b", "c"]);
    assert!(!plan_sweep(&all, &reachable).contains(&"a".to_string()));
}

#[test]
fn fsck_reports_a_corrupted_object() {
    let mut store = MemStore::new();
    let name = store.put(ObjectKind::Blob, b"contents");
    store.flip_byte(&name);
    let findings = fsck(&store).unwrap();
    assert!(findings
        .iter()
        .any(|f| matches!(f, FsckFinding::HashMismatch { object, .. } if object == &name)));
}

#[test]
fn fsck_reports_a_broken_parent_link() {
    let mut store = MemStore::new();
    let missing = "0".repeat(64);
    let event = store.put_json(
        ObjectKind::Event,
        &json!({ "content": "x", "parents": [missing] }),
    );
    let findings = fsck(&store).unwrap();
    assert!(findings
        .iter()
        .any(|f| matches!(f, FsckFinding::MissingParent { event: e, .. } if e == &event)));
}

#[test]
fn fsck_is_silent_on_a_healthy_store() {
    let mut store = MemStore::new();
    store.put(ObjectKind::Blob, b"contents");
    assert_eq!(fsck(&store).unwrap(), Vec::new());
}

#[test]
fn an_unambiguous_move_installs() {
    let expected = [FileFact {
        path: "a/src/lib.rs".to_string(),
        hash: "h1".to_string(),
    }];
    let observed = [FileFact {
        path: "a/src/moved.rs".to_string(),
        hash: "h1".to_string(),
    }];
    assert_eq!(
        plan_restore(&expected, &observed),
        RestorePlan::Apply(vec![RestoreStep::Move {
            from: "a/src/moved.rs".to_string(),
            to: "a/src/lib.rs".to_string(),
        }])
    );
}

#[test]
fn two_candidates_block_the_repair() {
    let expected = [FileFact {
        path: "a/src/lib.rs".to_string(),
        hash: "h1".to_string(),
    }];
    let observed = [
        FileFact {
            path: "a/src/one.rs".to_string(),
            hash: "h1".to_string(),
        },
        FileFact {
            path: "a/src/two.rs".to_string(),
            hash: "h1".to_string(),
        },
    ];
    assert_eq!(
        plan_restore(&expected, &observed),
        RestorePlan::Blocked {
            path: "a/src/lib.rs".to_string(),
            candidates: vec!["a/src/one.rs".to_string(), "a/src/two.rs".to_string()],
        }
    );
}

#[test]
fn a_missing_file_with_no_candidate_is_rewritten_from_the_store() {
    let expected = [FileFact {
        path: "a/src/lib.rs".to_string(),
        hash: "h1".to_string(),
    }];
    assert_eq!(
        plan_restore(&expected, &[]),
        RestorePlan::Apply(vec![RestoreStep::Write {
            path: "a/src/lib.rs".to_string(),
            hash: "h1".to_string(),
        }])
    );
}

#[test]
fn a_matching_tree_needs_no_repair() {
    let facts = [FileFact {
        path: "a/src/lib.rs".to_string(),
        hash: "h1".to_string(),
    }];
    assert_eq!(
        plan_restore(&facts, &facts),
        RestorePlan::Apply(Vec::new())
    );
}
