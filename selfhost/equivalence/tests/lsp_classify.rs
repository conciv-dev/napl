use hash::content_hash;
use napl_lsp::classify::{finish, prepare, PromptStatus};
use schemas_map::{
    empty_map, record_attribution, record_unattributed, AttributionInput, FileInput, NaplMap,
    UnattributedInput,
};

const REL: &str = "examples/greeting.napl";
const RAW_TS: &str = "---\nmodule: greeting\ntargets: [typescript]\n---\nGreet a user.\n";
const RAW_TS_REACT: &str =
    "---\nmodule: greeting\ntargets: [typescript, react]\n---\nGreet a user.\n";

fn prepare_error(rel: &str, raw: &str, map: &NaplMap) -> String {
    match prepare(rel, raw, map) {
        Ok(_) => panic!("expected a frontmatter error"),
        Err(error) => error,
    }
}

fn describe(status: PromptStatus) -> String {
    match status {
        PromptStatus::Clean => "Clean".to_string(),
        PromptStatus::PromptStale { detail } => format!("PromptStale({detail})"),
        PromptStatus::Drift { target, file } => format!("Drift({target},{file})"),
        PromptStatus::Unattributed => "Unattributed".to_string(),
    }
}

fn attributed_map(prompt_hash: &str, declared: &[&str], recorded_targets: &[&str]) -> NaplMap {
    let mut map = empty_map();
    for target in recorded_targets {
        record_attribution(
            &mut map,
            &AttributionInput {
                rel: REL.to_string(),
                module: "greeting".to_string(),
                prompt_hash: prompt_hash.to_string(),
                target: (*target).to_string(),
                declared_targets: declared.iter().map(|t| (*t).to_string()).collect(),
                files: vec![FileInput {
                    file_path: ".napl/src/typescript/greeting.ts".to_string(),
                    hash: "h1".to_string(),
                }],
            },
        );
    }
    map
}

fn unattributed_map(prompt_hash: &str) -> NaplMap {
    let mut map = empty_map();
    record_unattributed(
        &mut map,
        &UnattributedInput {
            rel: REL.to_string(),
            module: "greeting".to_string(),
            prompt_hash: prompt_hash.to_string(),
            target: "typescript".to_string(),
            declared_targets: vec!["typescript".to_string()],
            files: vec![".napl/src/typescript/greeting.ts".to_string()],
        },
    );
    map
}

#[test]
fn prepare_rejects_missing_frontmatter() {
    let map = empty_map();
    let error = prepare_error(REL, "no frontmatter here\n", &map);
    assert_eq!(
        error,
        "missing YAML frontmatter: a prompt file must start with a --- delimited block"
    );
}

#[test]
fn prepare_rejects_empty_module() {
    let map = empty_map();
    let error = prepare_error(REL, "---\nmodule: \"\"\n---\nbody\n", &map);
    assert_eq!(error, "module must not be empty");
}

#[test]
fn prepare_reports_invalid_yaml_with_prefix() {
    let map = empty_map();
    let error = prepare_error(REL, "---\ndeps: []\n---\nbody\n", &map);
    assert!(
        error.starts_with("invalid YAML frontmatter:"),
        "unexpected error: {error}"
    );
}

#[test]
fn prepare_does_not_need_drift_without_record() {
    let map = empty_map();
    let prepared = prepare(REL, RAW_TS, &map).unwrap();
    assert!(!prepared.needs_drift());
}

#[test]
fn prepare_needs_drift_when_record_present() {
    let map = attributed_map(&content_hash(RAW_TS), &["typescript"], &["typescript"]);
    let prepared = prepare(REL, RAW_TS, &map).unwrap();
    assert!(prepared.needs_drift());
}

#[test]
fn finish_reports_never_generated_without_record() {
    let map = empty_map();
    let prepared = prepare(REL, RAW_TS, &map).unwrap();
    let status = finish(&prepared, REL, &map, None);
    assert_eq!(describe(status), "PromptStale(never generated)");
}

#[test]
fn finish_reports_clean_for_attributed_matching_prompt() {
    let map = attributed_map(&content_hash(RAW_TS), &["typescript"], &["typescript"]);
    let prepared = prepare(REL, RAW_TS, &map).unwrap();
    let status = finish(&prepared, REL, &map, None);
    assert_eq!(describe(status), "Clean");
}

#[test]
fn finish_reports_drift_when_sampled() {
    let map = attributed_map(&content_hash(RAW_TS), &["typescript"], &["typescript"]);
    let prepared = prepare(REL, RAW_TS, &map).unwrap();
    let status = finish(
        &prepared,
        REL,
        &map,
        Some(("typescript".to_string(), "greeting.ts".to_string())),
    );
    assert_eq!(describe(status), "Drift(typescript,greeting.ts)");
}

#[test]
fn finish_reports_unattributed() {
    let map = unattributed_map(&content_hash(RAW_TS));
    let prepared = prepare(REL, RAW_TS, &map).unwrap();
    let status = finish(&prepared, REL, &map, None);
    assert_eq!(describe(status), "Unattributed");
}

#[test]
fn finish_prefers_drift_over_unattributed() {
    let map = unattributed_map(&content_hash(RAW_TS));
    let prepared = prepare(REL, RAW_TS, &map).unwrap();
    let status = finish(
        &prepared,
        REL,
        &map,
        Some(("typescript".to_string(), "greeting.ts".to_string())),
    );
    assert_eq!(describe(status), "Drift(typescript,greeting.ts)");
}

#[test]
fn finish_reports_target_not_generated() {
    let map = attributed_map(&content_hash(RAW_TS_REACT), &["typescript", "react"], &["typescript"]);
    let prepared = prepare(REL, RAW_TS_REACT, &map).unwrap();
    let status = finish(&prepared, REL, &map, None);
    assert_eq!(describe(status), "PromptStale(react: not generated)");
}

#[test]
fn finish_reports_prompt_changed_since_gen() {
    let map = attributed_map(&content_hash("stale text\n"), &["typescript"], &["typescript"]);
    let prepared = prepare(REL, RAW_TS, &map).unwrap();
    let status = finish(&prepared, REL, &map, None);
    assert_eq!(describe(status), "PromptStale(prompt changed since gen)");
}
