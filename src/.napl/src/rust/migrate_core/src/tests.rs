use std::collections::{BTreeMap, BTreeSet};

use store_objects::{
    LegacyClassification, ModuleState, RootEntry, Snapshot, TargetArtifacts,
};

use crate::{
    audit, build_staged_store, classification_severity, classify_chain, compare_to_sanctioned,
    event_object, legacy_event, line_blob, module_state_object, parse_journal, render_audit_report,
    snapshot_object, AuditResult, ChainStep, MigrateDecision,
};

const A64: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B64: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const E64: &str = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const F64: &str = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
const H1_64: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const H2_64: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const H3_64: &str = "3333333333333333333333333333333333333333333333333333333333333333";
const H4_64: &str = "4444444444444444444444444444444444444444444444444444444444444444";
const H5_64: &str = "5555555555555555555555555555555555555555555555555555555555555555";
const H9_64: &str = "9999999999999999999999999999999999999999999999999999999999999999";
const ZERO64: &str = "0000000000000000000000000000000000000000000000000000000000000000";

const LINE_VALID: &str = "{\"gen\":1,\"module\":\"greeting\",\"target\":\"rust\",\"files\":[{\"path\":\"g.rs\",\"hashBefore\":null,\"hashAfter\":\"2222222222222222222222222222222222222222222222222222222222222222\"}]}";
const LINE_CORRUPT_JSON: &str = "{ this is not valid json";
const LINE_CORRUPT_SHAPE: &str = "{\"gen\":\"one\",\"module\":\"greeting\"}";
const LINE_EXTRA_FIELDS: &str = "{\"gen\":3,\"timestamp\":\"2026-07-24T00:00:00.000Z\",\"module\":\"greeting\",\"target\":\"rust\",\"promptHash\":\"1111111111111111111111111111111111111111111111111111111111111111\",\"promptDiff\":\"\",\"mode\":\"full\",\"files\":[{\"path\":\"g.rs\",\"patch\":\"@@ -0,0 +1 @@\\n+x\",\"hashBefore\":null,\"hashAfter\":\"2222222222222222222222222222222222222222222222222222222222222222\"}]}";
const LINE_MISSING_BEFORE: &str = "{\"gen\":1,\"module\":\"greeting\",\"target\":\"rust\",\"files\":[{\"path\":\"g.rs\",\"hashAfter\":\"2222222222222222222222222222222222222222222222222222222222222222\"}]}";
const LINE_MISSING_AFTER: &str = "{\"gen\":1,\"module\":\"greeting\",\"target\":\"rust\",\"files\":[{\"path\":\"g.rs\",\"hashBefore\":\"1111111111111111111111111111111111111111111111111111111111111111\"}]}";
const LINE_NULL_BEFORE: &str = "{\"gen\":1,\"module\":\"greeting\",\"files\":[{\"path\":\"c.rs\",\"hashBefore\":null,\"hashAfter\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"}]}";
const LINE_NULL_AFTER: &str = "{\"gen\":1,\"module\":\"greeting\",\"files\":[{\"path\":\"d.rs\",\"hashBefore\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"hashAfter\":null}]}";

const LINE_A: &str = LINE_VALID;
const LINE_A_NAME: &str = "ed2f545b2702bcc01d9d013e8c0719e330c176c7729b6fe6b73c0f4310a35360";
const LEG_MISSING_NAME: &str = "fba5e4f9532e4dd01d1f9571b46afafced354533db1730806acb703643fd05f4";
const LEG_EXACT_NAME: &str = "65407002b376af4c707dbab5e9a668c743cffb1bd14ef427ca64cf49be8c4fff";
const MS_SEED_NAME: &str = "e4351cea324d75b2362a7321008ddc4d9b98b0ea13f57650445dab61bb0aa272";
const SNAP_NAME: &str = "8157965a4ea89aff71b226fffc08298376f1cbe6e2b113b7d3b34c5ff7a0e845";
const STAGED_GREETING_HEAD: &str =
    "8e640fcf87640f7432fa44c8e44b81686ad4b6c67dccebe573c463d7fb8172c0";
const STAGED_CURRENT_ONLY_HEAD: &str =
    "8ea748a37b92e975faeef61ca5ff0a4fb740c64f48f10f8fb1e706f7ea095a8d";
const STAGED_CURRENT_ONLY_ENVELOPE: &str = "napl-store snapshot v1 271\n{\"parents\":[\"0000000000000000000000000000000000000000000000000000000000000000\"],\"root\":{\"greeting\":{\"eventHead\":\"0000000000000000000000000000000000000000000000000000000000000000\",\"moduleState\":\"e4351cea324d75b2362a7321008ddc4d9b98b0ea13f57650445dab61bb0aa272\"}},\"seq\":1}\n";

const LEG_TIMESTAMP: &str = "2026-07-25T00:00:00Z";

const JRN_CLEAN: &str = concat!(
    "{\"gen\":1,\"module\":\"m\",\"target\":\"rust\",\"files\":[{\"path\":\"a.rs\",\"hashBefore\":null,\"hashAfter\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"}]}\n",
    "{\"gen\":2,\"module\":\"m\",\"target\":\"rust\",\"files\":[{\"path\":\"b.rs\",\"hashBefore\":null,\"hashAfter\":\"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\"}]}\n",
);

const JRN_MIXED: &str = concat!(
    "{\"gen\":1,\"module\":\"m\",\"target\":\"rust\",\"files\":[{\"path\":\"a.rs\",\"hashBefore\":null,\"hashAfter\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"}]}\n",
    "{\"gen\":2,\"module\":\"m\",\"target\":\"rust\",\"files\":[{\"path\":\"b.rs\",\"hashBefore\":\"eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee\",\"hashAfter\":\"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\"}]}\n",
    "{\"gen\":3,\"module\":\"m\",\"target\":\"rust\",\"files\":[{\"path\":\"c.rs\",\"hashBefore\":null,\"hashAfter\":\"1111111111111111111111111111111111111111111111111111111111111111\"}]}\n",
    "{\"gen\":4,\"module\":\"m\",\"target\":\"rust\",\"files\":[{\"path\":\"c.rs\",\"hashBefore\":\"9999999999999999999999999999999999999999999999999999999999999999\",\"hashAfter\":\"2222222222222222222222222222222222222222222222222222222222222222\"}]}\n",
    "{\"gen\":5,\"module\":\"m\",\"target\":\"rust\",\"files\":[{\"path\":\"d.rs\",\"hashBefore\":null,\"hashAfter\":\"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd\"}]}\n",
    "{ this is not valid json\n",
);

const STAGED_LINE_1: &str = "{\"gen\":1,\"module\":\"greeting\",\"files\":[{\"path\":\"f.rs\",\"hashBefore\":\"eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee\",\"hashAfter\":\"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\"}]}";
const STAGED_LINE_2: &str = "{\"gen\":2,\"module\":\"greeting\",\"target\":\"rust\",\"files\":[{\"path\":\"g.rs\",\"hashBefore\":null,\"hashAfter\":\"2222222222222222222222222222222222222222222222222222222222222222\"}]}";

fn inventory(modules: &[&str]) -> BTreeSet<String> {
    modules.iter().map(|module| module.to_string()).collect()
}

fn step(gen: u64, hash_before: Option<&str>, hash_after: Option<&str>) -> ChainStep {
    ChainStep {
        gen,
        hash_before: hash_before.map(str::to_string),
        hash_after: hash_after.map(str::to_string),
    }
}

fn ms_seed() -> ModuleState {
    let mut targets = BTreeMap::new();
    targets.insert(
        "rust".to_string(),
        TargetArtifacts {
            generated_tree: H3_64.to_string(),
            attribution: Some(H4_64.to_string()),
        },
    );
    ModuleState {
        prompt_blob: H1_64.to_string(),
        block_index: H2_64.to_string(),
        mapl: Some(H5_64.to_string()),
        ir: None,
        targets,
    }
}

fn canonical_payload<T: serde::Serialize>(value: &T) -> Vec<u8> {
    let json = serde_json::to_value(value).expect("value serializes to JSON");
    store_hash::canonical_json(&json)
}

#[test]
fn ch_exact_create_classifies_exact() {
    let steps = vec![step(1, None, Some(A64))];
    assert_eq!(
        classify_chain(&steps, Some(A64)),
        LegacyClassification::Exact
    );
}

#[test]
fn ch_exact_multi_classifies_exact() {
    let steps = vec![step(1, None, Some(H1_64)), step(2, Some(H1_64), Some(H2_64))];
    assert_eq!(
        classify_chain(&steps, Some(H2_64)),
        LegacyClassification::Exact
    );
}

#[test]
fn ch_missing_prefix_classifies_missing_prefix() {
    let steps = vec![step(5, Some(E64), Some(B64))];
    assert_eq!(
        classify_chain(&steps, Some(B64)),
        LegacyClassification::MissingPrefix
    );
}

#[test]
fn ch_inconsist_before_classifies_inconsistent_before() {
    let steps = vec![step(1, None, Some(H1_64)), step(2, Some(H9_64), Some(H2_64))];
    assert_eq!(
        classify_chain(&steps, Some(H2_64)),
        LegacyClassification::InconsistentBefore
    );
}

#[test]
fn ch_inconsist_after_classifies_inconsistent_after() {
    let steps = vec![step(1, None, Some(H1_64))];
    assert_eq!(
        classify_chain(&steps, Some(H2_64)),
        LegacyClassification::InconsistentAfter
    );
}

#[test]
fn ch_missing_prefix_and_after_classifies_inconsistent_after() {
    let steps = vec![step(5, Some(E64), Some(B64))];
    assert_eq!(
        classify_chain(&steps, Some(F64)),
        LegacyClassification::InconsistentAfter
    );
}

#[test]
fn severity_order_is_strictly_increasing() {
    assert_eq!(classification_severity(LegacyClassification::Exact), 0);
    assert_eq!(
        classification_severity(LegacyClassification::MissingPrefix),
        1
    );
    assert_eq!(
        classification_severity(LegacyClassification::InconsistentBefore),
        2
    );
    assert_eq!(
        classification_severity(LegacyClassification::InconsistentAfter),
        3
    );
    assert_eq!(
        classification_severity(LegacyClassification::Unreconstructable),
        4
    );
}

#[test]
fn line_valid_parses_to_one_entry() {
    let parsed = parse_journal(LINE_VALID);
    assert!(parsed.corrupt.is_empty());
    assert_eq!(parsed.entries.len(), 1);
    let entry = &parsed.entries[0];
    assert_eq!(entry.line, 1);
    assert_eq!(entry.gen, 1);
    assert_eq!(entry.module, "greeting");
    assert_eq!(entry.target.as_deref(), Some("rust"));
    assert_eq!(entry.files.len(), 1);
    assert_eq!(entry.files[0].path, "g.rs");
    assert_eq!(entry.files[0].hash_before, None);
    assert_eq!(entry.files[0].hash_after.as_deref(), Some(H2_64));
    assert_eq!(entry.raw, LINE_VALID);
}

#[test]
fn line_corrupt_json_is_corrupt() {
    let parsed = parse_journal(LINE_CORRUPT_JSON);
    assert!(parsed.entries.is_empty());
    assert_eq!(parsed.corrupt.len(), 1);
    assert_eq!(parsed.corrupt[0].line, 1);
    assert_eq!(parsed.corrupt[0].raw, LINE_CORRUPT_JSON);
}

#[test]
fn line_corrupt_shape_is_corrupt() {
    let parsed = parse_journal(LINE_CORRUPT_SHAPE);
    assert!(parsed.entries.is_empty());
    assert_eq!(parsed.corrupt.len(), 1);
    assert_eq!(parsed.corrupt[0].line, 1);
    assert_eq!(parsed.corrupt[0].raw, LINE_CORRUPT_SHAPE);
}

#[test]
fn line_extra_fields_parses_and_ignores_extras() {
    let parsed = parse_journal(LINE_EXTRA_FIELDS);
    assert!(parsed.corrupt.is_empty());
    assert_eq!(parsed.entries.len(), 1);
    let entry = &parsed.entries[0];
    assert_eq!(entry.line, 1);
    assert_eq!(entry.gen, 3);
    assert_eq!(entry.module, "greeting");
    assert_eq!(entry.target.as_deref(), Some("rust"));
    assert_eq!(entry.files.len(), 1);
    assert_eq!(entry.files[0].path, "g.rs");
    assert_eq!(entry.files[0].hash_before, None);
    assert_eq!(entry.files[0].hash_after.as_deref(), Some(H2_64));
    assert_eq!(entry.raw, LINE_EXTRA_FIELDS);
}

#[test]
fn line_missing_before_is_corrupt() {
    let parsed = parse_journal(LINE_MISSING_BEFORE);
    assert!(parsed.entries.is_empty());
    assert_eq!(parsed.corrupt.len(), 1);
    assert_eq!(parsed.corrupt[0].line, 1);
    assert_eq!(parsed.corrupt[0].raw, LINE_MISSING_BEFORE);
}

#[test]
fn line_missing_after_is_corrupt() {
    let parsed = parse_journal(LINE_MISSING_AFTER);
    assert!(parsed.entries.is_empty());
    assert_eq!(parsed.corrupt.len(), 1);
    assert_eq!(parsed.corrupt[0].line, 1);
    assert_eq!(parsed.corrupt[0].raw, LINE_MISSING_AFTER);
}

#[test]
fn line_null_before_parses_as_a_creation() {
    let parsed = parse_journal(LINE_NULL_BEFORE);
    assert!(parsed.corrupt.is_empty());
    assert_eq!(parsed.entries.len(), 1);
    let entry = &parsed.entries[0];
    assert_eq!(entry.gen, 1);
    assert_eq!(entry.module, "greeting");
    assert_eq!(entry.files.len(), 1);
    assert_eq!(entry.files[0].path, "c.rs");
    assert_eq!(entry.files[0].hash_before, None);
    assert_eq!(entry.files[0].hash_after.as_deref(), Some(A64));
}

#[test]
fn line_null_after_parses_as_a_deletion() {
    let parsed = parse_journal(LINE_NULL_AFTER);
    assert!(parsed.corrupt.is_empty());
    assert_eq!(parsed.entries.len(), 1);
    let entry = &parsed.entries[0];
    assert_eq!(entry.gen, 1);
    assert_eq!(entry.module, "greeting");
    assert_eq!(entry.files.len(), 1);
    assert_eq!(entry.files[0].path, "d.rs");
    assert_eq!(entry.files[0].hash_before.as_deref(), Some(A64));
    assert_eq!(entry.files[0].hash_after, None);
}

#[test]
fn jrn_clean_renders_the_clean_report() {
    let journal = parse_journal(JRN_CLEAN);
    let mut current = BTreeMap::new();
    current.insert("a.rs".to_string(), A64.to_string());
    current.insert("b.rs".to_string(), B64.to_string());
    let result = audit(&journal, &current, &inventory(&["m"]));
    assert_eq!(
        render_audit_report(&result),
        concat!(
            "napl migrate audit v1\n",
            "entries 2\n",
            "corrupt-lines 0\n",
            "chains 2\n",
            "exact 2\n",
            "missing-prefix 0\n",
            "inconsistent-before 0\n",
            "inconsistent-after 0\n",
            "unreconstructable 0\n",
            "\n",
            "verdict clean\n",
        )
    );
}

#[test]
fn jrn_mixed_renders_the_anomaly_report() {
    let journal = parse_journal(JRN_MIXED);
    let mut current = BTreeMap::new();
    current.insert("a.rs".to_string(), A64.to_string());
    current.insert("b.rs".to_string(), B64.to_string());
    current.insert("c.rs".to_string(), H2_64.to_string());
    current.insert("d.rs".to_string(), F64.to_string());
    let result = audit(&journal, &current, &inventory(&["m"]));
    assert_eq!(
        render_audit_report(&result),
        concat!(
            "napl migrate audit v1\n",
            "entries 5\n",
            "corrupt-lines 1\n",
            "chains 5\n",
            "exact 1\n",
            "missing-prefix 1\n",
            "inconsistent-before 1\n",
            "inconsistent-after 1\n",
            "unreconstructable 1\n",
            "\n",
            "inconsistent-after d.rs\n",
            "inconsistent-before c.rs\n",
            "missing-prefix b.rs\n",
            "unreconstructable line:6\n",
            "verdict anomalies\n",
        )
    );
}

#[test]
fn audit_current_only_reports_the_scar() {
    let journal = parse_journal("");
    let current = BTreeMap::new();
    let result = audit(&journal, &current, &inventory(&["greeting"]));
    assert_eq!(result.entries, 0);
    assert!(result.chains.is_empty());
    assert!(result.corrupt_lines.is_empty());
    assert_eq!(result.current_state_only, vec!["greeting".to_string()]);
    assert_eq!(
        render_audit_report(&result),
        concat!(
            "napl migrate audit v1\n",
            "entries 0\n",
            "corrupt-lines 0\n",
            "chains 0\n",
            "exact 0\n",
            "missing-prefix 0\n",
            "inconsistent-before 0\n",
            "inconsistent-after 0\n",
            "unreconstructable 0\n",
            "\n",
            "current-state-only greeting\n",
            "verdict anomalies\n",
        )
    );
}

#[test]
fn line_a_blob_pins_its_envelope_and_name() {
    let blob = line_blob(LINE_A);
    let mut expected = b"napl-store blob v1 168\n".to_vec();
    expected.extend_from_slice(LINE_A.as_bytes());
    assert_eq!(blob.envelope, expected);
    assert_eq!(blob.name, LINE_A_NAME);
}

#[test]
fn leg_missing_pins_its_canonical_bytes_and_name() {
    let event = legacy_event(
        "greeting",
        None,
        1,
        LegacyClassification::MissingPrefix,
        H5_64,
        LEG_TIMESTAMP,
        Vec::new(),
    );
    assert_eq!(
        canonical_payload(&event),
        LEG_MISSING_CANON.as_bytes().to_vec()
    );
    let staged = event_object(&event);
    assert_eq!(staged.name, LEG_MISSING_NAME);
    assert_eq!(staged.name, store_objects::event_object_name(&event));
}

#[test]
fn leg_exact_pins_its_canonical_bytes_and_name() {
    let event = legacy_event(
        "greeting",
        Some("rust"),
        2,
        LegacyClassification::Exact,
        LINE_A_NAME,
        LEG_TIMESTAMP,
        vec![LEG_MISSING_NAME.to_string()],
    );
    assert_eq!(
        canonical_payload(&event),
        LEG_EXACT_CANON.as_bytes().to_vec()
    );
    let staged = event_object(&event);
    assert_eq!(staged.name, LEG_EXACT_NAME);
    assert_eq!(staged.name, store_objects::event_object_name(&event));
}

#[test]
fn ms_seed_pins_its_canonical_bytes_and_name() {
    let state = ms_seed();
    assert_eq!(canonical_payload(&state), MS_SEED_CANON.as_bytes().to_vec());
    let staged = module_state_object(&state);
    assert_eq!(staged.name, MS_SEED_NAME);
    assert_eq!(
        staged.name,
        store_objects::module_state_object_name(&state)
    );
}

#[test]
fn snap_pins_its_canonical_bytes_and_name() {
    let mut root = BTreeMap::new();
    root.insert(
        "greeting".to_string(),
        RootEntry {
            module_state: MS_SEED_NAME.to_string(),
            event_head: LEG_EXACT_NAME.to_string(),
        },
    );
    let snapshot = Snapshot {
        parents: vec![ZERO64.to_string()],
        seq: 2,
        root,
    };
    assert_eq!(
        canonical_payload(&snapshot),
        SNAP_CANON.as_bytes().to_vec()
    );
    let staged = snapshot_object(&snapshot);
    assert_eq!(staged.name, SNAP_NAME);
    assert_eq!(staged.name, store_objects::snapshot_object_name(&snapshot));
}

#[test]
fn staged_greeting_pins_its_head() {
    let text = format!("{STAGED_LINE_1}\n{STAGED_LINE_2}\n");
    let journal = parse_journal(&text);
    let mut chains = BTreeMap::new();
    chains.insert("f.rs".to_string(), LegacyClassification::MissingPrefix);
    chains.insert("g.rs".to_string(), LegacyClassification::Exact);
    let audit_result = AuditResult {
        entries: 2,
        corrupt_lines: Vec::new(),
        chains,
        current_state_only: Vec::new(),
    };
    let mut seeds = BTreeMap::new();
    seeds.insert("greeting".to_string(), ms_seed());
    let staged = build_staged_store(&journal, &audit_result, &seeds, ZERO64);
    assert_eq!(staged.head, STAGED_GREETING_HEAD);
}

#[test]
fn staged_current_only_roots_at_the_genesis_parent() {
    let journal = parse_journal("");
    let audit_result = audit(&journal, &BTreeMap::new(), &BTreeSet::new());
    let mut seeds = BTreeMap::new();
    seeds.insert("greeting".to_string(), ms_seed());
    let staged = build_staged_store(&journal, &audit_result, &seeds, ZERO64);
    assert_eq!(staged.head, STAGED_CURRENT_ONLY_HEAD);
    assert_eq!(
        staged.objects.get(STAGED_CURRENT_ONLY_HEAD),
        Some(&STAGED_CURRENT_ONLY_ENVELOPE.as_bytes().to_vec())
    );
}

#[test]
fn cmp_same_proceeds() {
    let mut chains = BTreeMap::new();
    chains.insert("c.rs".to_string(), LegacyClassification::InconsistentBefore);
    let current = AuditResult {
        entries: 1,
        corrupt_lines: Vec::new(),
        chains: chains.clone(),
        current_state_only: Vec::new(),
    };
    let sanctioned = AuditResult {
        entries: 1,
        corrupt_lines: Vec::new(),
        chains,
        current_state_only: Vec::new(),
    };
    assert_eq!(
        compare_to_sanctioned(&current, &sanctioned),
        MigrateDecision::Proceed
    );
}

#[test]
fn cmp_worse_aborts_naming_the_path() {
    let mut current_chains = BTreeMap::new();
    current_chains.insert("c.rs".to_string(), LegacyClassification::InconsistentAfter);
    let mut sanctioned_chains = BTreeMap::new();
    sanctioned_chains.insert("c.rs".to_string(), LegacyClassification::InconsistentBefore);
    let current = AuditResult {
        entries: 1,
        corrupt_lines: Vec::new(),
        chains: current_chains,
        current_state_only: Vec::new(),
    };
    let sanctioned = AuditResult {
        entries: 1,
        corrupt_lines: Vec::new(),
        chains: sanctioned_chains,
        current_state_only: Vec::new(),
    };
    assert_eq!(
        compare_to_sanctioned(&current, &sanctioned),
        MigrateDecision::Abort(vec!["c.rs".to_string()])
    );
}

#[test]
fn cmp_new_corrupt_aborts_naming_the_line() {
    let current = AuditResult {
        entries: 1,
        corrupt_lines: vec![4],
        chains: BTreeMap::new(),
        current_state_only: Vec::new(),
    };
    let sanctioned = AuditResult {
        entries: 1,
        corrupt_lines: Vec::new(),
        chains: BTreeMap::new(),
        current_state_only: Vec::new(),
    };
    assert_eq!(
        compare_to_sanctioned(&current, &sanctioned),
        MigrateDecision::Abort(vec!["line:4".to_string()])
    );
}

#[test]
fn cmp_new_anomaly_aborts_naming_the_new_path() {
    let mut current_chains = BTreeMap::new();
    current_chains.insert("b.rs".to_string(), LegacyClassification::MissingPrefix);
    let current = AuditResult {
        entries: 1,
        corrupt_lines: Vec::new(),
        chains: current_chains,
        current_state_only: Vec::new(),
    };
    let sanctioned = AuditResult {
        entries: 1,
        corrupt_lines: Vec::new(),
        chains: BTreeMap::new(),
        current_state_only: Vec::new(),
    };
    assert_eq!(
        compare_to_sanctioned(&current, &sanctioned),
        MigrateDecision::Abort(vec!["b.rs".to_string()])
    );
}

#[test]
fn cmp_new_scar_aborts_naming_the_module() {
    let current = AuditResult {
        entries: 0,
        corrupt_lines: Vec::new(),
        chains: BTreeMap::new(),
        current_state_only: vec!["greeting".to_string()],
    };
    let sanctioned = AuditResult {
        entries: 0,
        corrupt_lines: Vec::new(),
        chains: BTreeMap::new(),
        current_state_only: Vec::new(),
    };
    assert_eq!(
        compare_to_sanctioned(&current, &sanctioned),
        MigrateDecision::Abort(vec!["current-state-only:greeting".to_string()])
    );
}

#[test]
fn cmp_same_scar_proceeds() {
    let current = AuditResult {
        entries: 0,
        corrupt_lines: Vec::new(),
        chains: BTreeMap::new(),
        current_state_only: vec!["greeting".to_string()],
    };
    let sanctioned = AuditResult {
        entries: 0,
        corrupt_lines: Vec::new(),
        chains: BTreeMap::new(),
        current_state_only: vec!["greeting".to_string()],
    };
    assert_eq!(
        compare_to_sanctioned(&current, &sanctioned),
        MigrateDecision::Proceed
    );
}

#[test]
fn cmp_gone_scar_proceeds() {
    let current = AuditResult {
        entries: 0,
        corrupt_lines: Vec::new(),
        chains: BTreeMap::new(),
        current_state_only: Vec::new(),
    };
    let sanctioned = AuditResult {
        entries: 0,
        corrupt_lines: Vec::new(),
        chains: BTreeMap::new(),
        current_state_only: vec!["greeting".to_string()],
    };
    assert_eq!(
        compare_to_sanctioned(&current, &sanctioned),
        MigrateDecision::Proceed
    );
}

const LEG_MISSING_CANON: &str = "{\"engine\":\"\",\"module\":\"greeting\",\"ordinal\":1,\"parents\":[],\"payload\":{\"fields\":{\"classification\":\"missing-prefix\",\"originalLine\":\"5555555555555555555555555555555555555555555555555555555555555555\"},\"kind\":\"legacy\"},\"stateAfter\":\"unknown\",\"stateBefore\":\"unknown\",\"timestamp\":\"2026-07-25T00:00:00Z\"}\n";
const LEG_EXACT_CANON: &str = "{\"engine\":\"\",\"module\":\"greeting\",\"ordinal\":2,\"parents\":[\"fba5e4f9532e4dd01d1f9571b46afafced354533db1730806acb703643fd05f4\"],\"payload\":{\"fields\":{\"classification\":\"exact\",\"originalLine\":\"ed2f545b2702bcc01d9d013e8c0719e330c176c7729b6fe6b73c0f4310a35360\"},\"kind\":\"legacy\"},\"stateAfter\":\"unknown\",\"stateBefore\":\"unknown\",\"target\":\"rust\",\"timestamp\":\"2026-07-25T00:00:00Z\"}\n";
const MS_SEED_CANON: &str = "{\"blockIndex\":\"2222222222222222222222222222222222222222222222222222222222222222\",\"mapl\":\"5555555555555555555555555555555555555555555555555555555555555555\",\"promptBlob\":\"1111111111111111111111111111111111111111111111111111111111111111\",\"targets\":{\"rust\":{\"attribution\":\"4444444444444444444444444444444444444444444444444444444444444444\",\"generatedTree\":\"3333333333333333333333333333333333333333333333333333333333333333\"}}}\n";
const SNAP_CANON: &str = "{\"parents\":[\"0000000000000000000000000000000000000000000000000000000000000000\"],\"root\":{\"greeting\":{\"eventHead\":\"65407002b376af4c707dbab5e9a668c743cffb1bd14ef427ca64cf49be8c4fff\",\"moduleState\":\"e4351cea324d75b2362a7321008ddc4d9b98b0ea13f57650445dab61bb0aa272\"}},\"seq\":2}\n";
