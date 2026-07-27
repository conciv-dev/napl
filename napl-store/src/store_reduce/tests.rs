use std::collections::BTreeMap;

use serde_json::json;
use crate::store_hash::ObjectKind;
use crate::store_objects::{
    Event, EventPayload, GenFields, GenMode, GenOutcome, LegacyClassification, LegacyFields,
    ModuleState, MoveFields, RewordFields, RootEntry, Snapshot, StateRef, TargetArtifacts,
};

use super::*;

const MODULE: &str = "greeting";
const TARGET: &str = "rust";
const PROMPT: &str = "The greeting module.\n";
const REWORDED_PROMPT: &str = "The greeting module, restated for clarity.\n";
const GENERATED_FILE: &str = "greeting.rs";
const TIMESTAMP: &str = "2026-07-26T00:00:00Z";
const ENGINE: &str = "napl-test";
const ABSENT_PARENT: &str =
    "0000000000000000000000000000000000000000000000000000000000000000";
const OTHER_PROMPT_HASH: &str =
    "1111111111111111111111111111111111111111111111111111111111111111";
const OTHER_TREE_HASH: &str =
    "2222222222222222222222222222222222222222222222222222222222222222";
const EMPTY_BUNDLE_BLOB: &str =
    "6dc9ca1a0fe393bbed56cce83d42aadded789fac58c3f5ef22d2c13bf25d1bdc";

struct MapProvider {
    objects: BTreeMap<String, Vec<u8>>,
    head: Option<String>,
}

impl ObjectProvider for MapProvider {
    fn object_bytes(&self, hash: &str) -> Option<Vec<u8>> {
        self.objects.get(hash).cloned()
    }

    fn head_snapshot_hash(&self) -> Option<String> {
        self.head.clone()
    }
}

struct Builder {
    objects: BTreeMap<String, Vec<u8>>,
}

fn builder() -> Builder {
    Builder {
        objects: BTreeMap::new(),
    }
}

impl Builder {
    fn publish(&mut self, kind: ObjectKind, payload: Vec<u8>) -> String {
        let name = store_hash::object_name(kind, &payload);
        self.objects
            .insert(name.clone(), store_hash::envelope_bytes(kind, &payload));
        name
    }

    fn publish_blob(&mut self, payload: &[u8]) -> String {
        self.publish(ObjectKind::Blob, payload.to_vec())
    }

    fn publish_json(&mut self, kind: ObjectKind, value: &Value) -> String {
        self.publish(kind, store_hash::canonical_json(value))
    }

    fn provider(self, head: String) -> MapProvider {
        MapProvider {
            objects: self.objects,
            head: Some(head),
        }
    }
}

struct Side {
    prompt_blob: String,
    block_index: String,
    generated_tree: String,
    attribution: Option<String>,
    state: String,
}

fn attribution_value() -> Value {
    json!({
        "module": MODULE,
        "target": TARGET,
        "entries": [
            {
                "promptLines": [1, 1],
                "file": GENERATED_FILE,
                "lines": [1, 1],
                "note": "the greeting function",
            }
        ],
    })
}

fn build_side(builder: &mut Builder, prompt: &str, file_body: &str, attributed: bool) -> Side {
    let prompt_blob = builder.publish_blob(prompt.as_bytes());
    let index = store_blocks::segment(prompt, store_blocks::SEG_VERSION);
    let block_index = builder.publish_json(
        ObjectKind::BlockIndex,
        &serde_json::to_value(&index).expect("a block index serializes"),
    );

    let file_blob = builder.publish_blob(file_body.as_bytes());
    let built = store_tree::build_tree(&[store_tree::TreeFile {
        path: GENERATED_FILE.to_string(),
        hash: file_blob,
        mode: store_tree::FILE_MODE,
    }])
    .expect("the one-file tree builds");
    for tree in built.objects.values() {
        builder.publish_json(
            ObjectKind::Tree,
            &serde_json::to_value(tree).expect("a tree serializes"),
        );
    }

    let attribution = if attributed {
        Some(builder.publish(
            ObjectKind::Blob,
            store_hash::canonical_json(&attribution_value()),
        ))
    } else {
        None
    };

    let state_value = serde_json::to_value(ModuleState {
        prompt_blob: prompt_blob.clone(),
        block_index: block_index.clone(),
        mapl: None,
        ir: None,
        targets: BTreeMap::from([(
            TARGET.to_string(),
            TargetArtifacts {
                generated_tree: built.root.clone(),
                attribution: attribution.clone(),
            },
        )]),
    })
    .expect("a module state serializes");
    let state = builder.publish_json(ObjectKind::ModuleState, &state_value);

    Side {
        prompt_blob,
        block_index,
        generated_tree: built.root,
        attribution,
        state,
    }
}

fn gen_event(
    builder: &mut Builder,
    parents: Vec<String>,
    ordinal: u64,
    outcome: GenOutcome,
    state_before: Option<StateRef>,
    state_after: Option<StateRef>,
) -> String {
    let task_bundle = builder.publish_blob(b"task bundle\n");
    let event = Event {
        parents,
        module: MODULE.to_string(),
        target: Some(TARGET.to_string()),
        ordinal,
        timestamp: TIMESTAMP.to_string(),
        engine: ENGINE.to_string(),
        state_before,
        state_after,
        payload: EventPayload::Gen(GenFields {
            mode: GenMode::Full,
            outcome,
            attempts: 1,
            task_bundle,
            diagnostics: Vec::new(),
            provenance: None,
            usage: Vec::new(),
        }),
        attempt_id: None,
    };
    builder.publish_json(
        ObjectKind::Event,
        &serde_json::to_value(&event).expect("an event serializes"),
    )
}

fn payload_event(
    builder: &mut Builder,
    parents: Vec<String>,
    ordinal: u64,
    state: &str,
    payload: EventPayload,
) -> String {
    let event = Event {
        parents,
        module: MODULE.to_string(),
        target: Some(TARGET.to_string()),
        ordinal,
        timestamp: TIMESTAMP.to_string(),
        engine: ENGINE.to_string(),
        state_before: Some(StateRef::State(state.to_string())),
        state_after: Some(StateRef::State(state.to_string())),
        payload,
        attempt_id: None,
    };
    builder.publish_json(
        ObjectKind::Event,
        &serde_json::to_value(&event).expect("an event serializes"),
    )
}

fn snapshot(
    builder: &mut Builder,
    parent: &str,
    seq: u64,
    module_state: &str,
    event_head: &str,
) -> String {
    let value = serde_json::to_value(Snapshot {
        parents: vec![parent.to_string()],
        seq,
        root: BTreeMap::from([(
            MODULE.to_string(),
            RootEntry {
                module_state: module_state.to_string(),
                event_head: event_head.to_string(),
            },
        )]),
    })
    .expect("a snapshot serializes");
    builder.publish_json(ObjectKind::Snapshot, &value)
}

struct Fixture {
    provider: MapProvider,
    side: Side,
    head: String,
    event_head: String,
}

fn rs_clean_parts(attributed: bool) -> (Builder, Side, String, String) {
    let mut builder = builder();
    let side = build_side(&mut builder, PROMPT, "pub fn greeting() {}\n", attributed);
    let event_head = gen_event(
        &mut builder,
        Vec::new(),
        1,
        GenOutcome::Ok,
        None,
        Some(StateRef::State(side.state.clone())),
    );
    let head = snapshot(&mut builder, ABSENT_PARENT, 1, &side.state, &event_head);
    (builder, side, event_head, head)
}

fn rs_clean() -> Fixture {
    let (builder, side, event_head, head) = rs_clean_parts(true);
    Fixture {
        provider: builder.provider(head.clone()),
        side,
        head,
        event_head,
    }
}

fn rs_unattrib() -> Fixture {
    let (builder, side, event_head, head) = rs_clean_parts(false);
    Fixture {
        provider: builder.provider(head.clone()),
        side,
        head,
        event_head,
    }
}

fn rs_reword() -> Fixture {
    let mut builder = builder();
    let side = build_side(&mut builder, PROMPT, "pub fn greeting() {}\n", true);
    let parent = gen_event(
        &mut builder,
        Vec::new(),
        1,
        GenOutcome::Ok,
        None,
        Some(StateRef::State(side.state.clone())),
    );
    let bundle = builder.publish_blob(b"reword bundle\n");
    let event_head = payload_event(
        &mut builder,
        vec![parent],
        2,
        &side.state,
        EventPayload::Reword(RewordFields {
            verdict: "accepted".to_string(),
            batch_id: "batch-1".to_string(),
            bundle,
        }),
    );
    let head = snapshot(&mut builder, ABSENT_PARENT, 2, &side.state, &event_head);
    Fixture {
        provider: builder.provider(head.clone()),
        side,
        head,
        event_head,
    }
}

fn rs_interrupted() -> Fixture {
    let mut builder = builder();
    let side = build_side(&mut builder, PROMPT, "pub fn greeting() {}\n", true);
    let event_head = gen_event(
        &mut builder,
        Vec::new(),
        1,
        GenOutcome::Interrupted,
        Some(StateRef::State(side.state.clone())),
        Some(StateRef::State(side.state.clone())),
    );
    let head = snapshot(&mut builder, ABSENT_PARENT, 1, &side.state, &event_head);
    Fixture {
        provider: builder.provider(head.clone()),
        side,
        head,
        event_head,
    }
}

fn rs_moved() -> Fixture {
    let mut builder = builder();
    let side = build_side(&mut builder, PROMPT, "pub fn greeting() {}\n", true);
    let parent = gen_event(
        &mut builder,
        Vec::new(),
        1,
        GenOutcome::Ok,
        None,
        Some(StateRef::State(side.state.clone())),
    );
    let event_head = payload_event(
        &mut builder,
        vec![parent],
        2,
        &side.state,
        EventPayload::Move(MoveFields {
            context: "src/greeting.napl".to_string(),
        }),
    );
    let head = snapshot(&mut builder, ABSENT_PARENT, 2, &side.state, &event_head);
    Fixture {
        provider: builder.provider(head.clone()),
        side,
        head,
        event_head,
    }
}

fn rs_bundle() -> Fixture {
    let mut builder = builder();
    let side = build_side(&mut builder, PROMPT, "pub fn greeting() {}\n", true);
    let event_head = gen_event(
        &mut builder,
        Vec::new(),
        1,
        GenOutcome::Ok,
        Some(StateRef::State(side.state.clone())),
        Some(StateRef::State(side.state.clone())),
    );
    let head = snapshot(&mut builder, ABSENT_PARENT, 1, &side.state, &event_head);
    Fixture {
        provider: builder.provider(head.clone()),
        side,
        head,
        event_head,
    }
}

struct DiffFixture {
    provider: MapProvider,
    old_side: Side,
    new_side: Side,
    event_head: String,
}

fn rs_diff() -> DiffFixture {
    let mut builder = builder();
    let old_side = build_side(&mut builder, PROMPT, "pub fn greeting() {}\n", true);
    let new_side = build_side(
        &mut builder,
        REWORDED_PROMPT,
        "pub fn greeting() -> &'static str { \"hi\" }\n",
        true,
    );
    let event_head = gen_event(
        &mut builder,
        Vec::new(),
        1,
        GenOutcome::Ok,
        Some(StateRef::State(old_side.state.clone())),
        Some(StateRef::State(new_side.state.clone())),
    );
    let head = snapshot(&mut builder, ABSENT_PARENT, 1, &new_side.state, &event_head);
    DiffFixture {
        provider: builder.provider(head),
        old_side,
        new_side,
        event_head,
    }
}

fn rs_history() -> MapProvider {
    let mut builder = builder();
    let older = build_side(&mut builder, PROMPT, "pub fn greeting() {}\n", true);
    let newer = build_side(
        &mut builder,
        PROMPT,
        "pub fn greeting() -> &'static str { \"hi\" }\n",
        true,
    );
    let first_event = gen_event(
        &mut builder,
        Vec::new(),
        1,
        GenOutcome::Ok,
        None,
        Some(StateRef::State(older.state.clone())),
    );
    let parent = snapshot(&mut builder, ABSENT_PARENT, 1, &older.state, &first_event);
    let second_event = gen_event(
        &mut builder,
        vec![first_event],
        2,
        GenOutcome::Ok,
        Some(StateRef::State(older.state.clone())),
        Some(StateRef::State(newer.state.clone())),
    );
    let head = snapshot(&mut builder, &parent, 2, &newer.state, &second_event);
    builder.provider(head)
}

struct LegacyFixture {
    provider: MapProvider,
    side: Side,
    legacy_event: Event,
}

fn rs_legacy() -> LegacyFixture {
    let mut builder = builder();
    let side = build_side(&mut builder, PROMPT, "pub fn greeting() {}\n", true);
    let original_line = builder.publish_blob(b"{\"kind\":\"gen\"}\n");
    let legacy = Event {
        parents: Vec::new(),
        module: MODULE.to_string(),
        target: Some(TARGET.to_string()),
        ordinal: 1,
        timestamp: TIMESTAMP.to_string(),
        engine: String::new(),
        state_before: Some(StateRef::Unknown),
        state_after: Some(StateRef::Unknown),
        payload: EventPayload::Legacy(LegacyFields {
            original_line,
            classification: LegacyClassification::Exact,
        }),
        attempt_id: None,
    };
    let legacy_name = builder.publish_json(
        ObjectKind::Event,
        &serde_json::to_value(&legacy).expect("an event serializes"),
    );
    let event_head = gen_event(
        &mut builder,
        vec![legacy_name],
        2,
        GenOutcome::Ok,
        None,
        Some(StateRef::State(side.state.clone())),
    );
    let head = snapshot(&mut builder, ABSENT_PARENT, 2, &side.state, &event_head);
    LegacyFixture {
        provider: builder.provider(head),
        side,
        legacy_event: legacy,
    }
}

fn rs_current_only() -> Fixture {
    let mut builder = builder();
    let side = build_side(&mut builder, PROMPT, "pub fn greeting() {}\n", true);
    let head = snapshot(
        &mut builder,
        GENESIS_SENTINEL,
        1,
        &side.state,
        GENESIS_SENTINEL,
    );
    Fixture {
        provider: builder.provider(head.clone()),
        side,
        head,
        event_head: GENESIS_SENTINEL.to_string(),
    }
}

fn rs_clean_missing_state() -> Fixture {
    let mut fixture = rs_clean();
    fixture.provider.objects.remove(&fixture.side.state);
    fixture
}

fn rs_clean_corrupt_head() -> Fixture {
    let mut fixture = rs_clean();
    let bogus = store_hash::envelope_bytes(ObjectKind::Snapshot, b"{}\n");
    fixture.provider.objects.insert(fixture.head.clone(), bogus);
    fixture
}

fn rs_clean_missing_event() -> Fixture {
    let mut fixture = rs_clean();
    fixture.provider.objects.remove(&fixture.event_head);
    fixture
}

fn matching(side: &Side) -> Observed {
    Observed {
        prompt_blob: Some(side.prompt_blob.clone()),
        generated_tree: Some(side.generated_tree.clone()),
    }
}

fn prompt_mismatch(side: &Side) -> Observed {
    Observed {
        prompt_blob: Some(OTHER_PROMPT_HASH.to_string()),
        generated_tree: Some(side.generated_tree.clone()),
    }
}

fn tree_mismatch(side: &Side) -> Observed {
    Observed {
        prompt_blob: Some(side.prompt_blob.clone()),
        generated_tree: Some(OTHER_TREE_HASH.to_string()),
    }
}

#[test]
fn classification_clean_renders_its_wire_token() {
    assert_eq!(
        serde_json::to_string(&Classification::Clean).expect("a classification serializes"),
        "\"clean\""
    );
}

#[test]
fn classification_never_generated_renders_its_wire_token() {
    assert_eq!(
        serde_json::to_string(&Classification::NeverGenerated).expect("a classification serializes"),
        "\"never-generated\""
    );
}

#[test]
fn classification_prompt_stale_renders_its_wire_token() {
    assert_eq!(
        serde_json::to_string(&Classification::PromptStale).expect("a classification serializes"),
        "\"prompt-stale\""
    );
}

#[test]
fn classification_drifted_renders_its_wire_token() {
    assert_eq!(
        serde_json::to_string(&Classification::Drifted).expect("a classification serializes"),
        "\"drifted\""
    );
}

#[test]
fn classification_unattributed_renders_its_wire_token() {
    assert_eq!(
        serde_json::to_string(&Classification::Unattributed).expect("a classification serializes"),
        "\"unattributed\""
    );
}

#[test]
fn classification_reworded_renders_its_wire_token() {
    assert_eq!(
        serde_json::to_string(&Classification::Reworded).expect("a classification serializes"),
        "\"reworded\""
    );
}

#[test]
fn classification_interrupted_renders_its_wire_token() {
    assert_eq!(
        serde_json::to_string(&Classification::Interrupted).expect("a classification serializes"),
        "\"interrupted\""
    );
}

#[test]
fn classification_moved_renders_its_wire_token() {
    assert_eq!(
        serde_json::to_string(&Classification::Moved).expect("a classification serializes"),
        "\"moved\""
    );
}

#[test]
fn classification_current_state_only_renders_its_wire_token() {
    assert_eq!(
        serde_json::to_string(&Classification::CurrentStateOnly)
            .expect("a classification serializes"),
        "\"current-state-only\""
    );
}

#[test]
fn classification_rejects_a_token_outside_the_set() {
    assert!(serde_json::from_str::<Classification>("\"stale\"").is_err());
}

#[test]
fn classify_reports_clean_over_a_matching_attributed_head() {
    let fixture = rs_clean();
    let observed = matching(&fixture.side);
    assert_eq!(
        classify(&fixture.provider, MODULE, TARGET, &observed),
        Ok(Classification::Clean)
    );
}

#[test]
fn classify_reports_never_generated_for_a_module_absent_from_head() {
    let fixture = rs_clean();
    let observed = matching(&fixture.side);
    assert_eq!(
        classify(&fixture.provider, "farewell", TARGET, &observed),
        Ok(Classification::NeverGenerated)
    );
}

#[test]
fn classify_reports_never_generated_for_a_target_absent_from_the_head_module_state() {
    let fixture = rs_clean();
    let observed = matching(&fixture.side);
    assert_eq!(
        classify(&fixture.provider, MODULE, "typescript", &observed),
        Ok(Classification::NeverGenerated)
    );
}

#[test]
fn classify_reports_prompt_stale_when_only_the_prompt_blob_differs() {
    let fixture = rs_clean();
    let observed = prompt_mismatch(&fixture.side);
    assert_eq!(
        classify(&fixture.provider, MODULE, TARGET, &observed),
        Ok(Classification::PromptStale)
    );
}

#[test]
fn classify_reports_drifted_when_only_the_generated_tree_differs() {
    let fixture = rs_clean();
    let observed = tree_mismatch(&fixture.side);
    assert_eq!(
        classify(&fixture.provider, MODULE, TARGET, &observed),
        Ok(Classification::Drifted)
    );
}

#[test]
fn classify_reports_unattributed_when_the_target_has_no_attribution() {
    let fixture = rs_unattrib();
    assert_eq!(fixture.side.attribution, None);
    let observed = matching(&fixture.side);
    assert_eq!(
        classify(&fixture.provider, MODULE, TARGET, &observed),
        Ok(Classification::Unattributed)
    );
}

#[test]
fn classify_reports_reworded_when_the_head_event_is_a_reword() {
    let fixture = rs_reword();
    let observed = matching(&fixture.side);
    assert_eq!(
        classify(&fixture.provider, MODULE, TARGET, &observed),
        Ok(Classification::Reworded)
    );
}

#[test]
fn classify_reports_interrupted_when_the_head_gen_was_interrupted() {
    let fixture = rs_interrupted();
    let observed = matching(&fixture.side);
    assert_eq!(
        classify(&fixture.provider, MODULE, TARGET, &observed),
        Ok(Classification::Interrupted)
    );
}

#[test]
fn classify_reports_moved_when_the_head_event_is_a_move() {
    let fixture = rs_moved();
    let observed = matching(&fixture.side);
    assert_eq!(
        classify(&fixture.provider, MODULE, TARGET, &observed),
        Ok(Classification::Moved)
    );
}

#[test]
fn classify_is_exact_over_a_chain_containing_a_legacy_event() {
    let fixture = rs_legacy();
    let observed = matching(&fixture.side);
    assert_eq!(
        classify(&fixture.provider, MODULE, TARGET, &observed),
        Ok(Classification::Clean)
    );
}

#[test]
fn classify_reports_current_state_only_over_a_historyless_head_root() {
    let fixture = rs_current_only();
    let observed = matching(&fixture.side);
    assert_eq!(
        classify(&fixture.provider, MODULE, TARGET, &observed),
        Ok(Classification::CurrentStateOnly)
    );
}

#[test]
fn event_graph_over_a_historyless_head_root_is_an_empty_node_list() {
    let fixture = rs_current_only();
    let nodes = event_graph(&fixture.provider, MODULE).expect("the graph walk succeeds");
    assert_eq!(nodes, Vec::new());
}

#[test]
fn event_by_ordinal_skips_a_historyless_head_root() {
    let fixture = rs_current_only();
    assert_eq!(event_by_ordinal(&fixture.provider, 1), Ok(None));
}

#[test]
fn prompt_bytes_at_head_returns_the_exact_stored_bytes() {
    let fixture = rs_clean();
    assert_eq!(
        prompt_bytes_at_head(&fixture.provider, MODULE),
        Ok(Some(b"The greeting module.\n".to_vec()))
    );
}

#[test]
fn prompt_bytes_at_head_is_none_for_a_module_absent_from_head() {
    let fixture = rs_clean();
    assert_eq!(prompt_bytes_at_head(&fixture.provider, "farewell"), Ok(None));
}

#[test]
fn bundle_since_without_a_baseline_answers_full_mode() {
    let fixture = rs_bundle();
    let query = bundle_since(&fixture.provider, MODULE, TARGET, None).expect("full mode answers");
    assert_eq!(query.mode, BundleMode::Full);
    let canonical = store_hash::canonical_json(
        &serde_json::to_value(&query).expect("a bundle query serializes"),
    );
    assert_eq!(
        String::from_utf8(canonical).expect("canonical JSON is UTF-8"),
        "{\"mode\":\"full\"}\n"
    );
}

#[test]
fn bundle_since_over_an_equal_baseline_assembles_the_empty_no_op_bundle() {
    let fixture = rs_bundle();
    let baseline = StateRef::State(fixture.side.state.clone());
    let query = bundle_since(&fixture.provider, MODULE, TARGET, Some(&baseline))
        .expect("the no-op bundle assembles");
    assert_eq!(query.mode, BundleMode::Diff);
    let bundle = query.bundle.expect("a diff-mode query carries a bundle");
    assert_eq!(store_diff::bundle_blob_name(&bundle), EMPTY_BUNDLE_BLOB);
}

#[test]
fn bundle_since_over_an_unknown_baseline_is_unsupported_for_legacy() {
    let fixture = rs_bundle();
    assert_eq!(
        bundle_since(&fixture.provider, MODULE, TARGET, Some(&StateRef::Unknown)),
        Err(ReduceError::UnsupportedForLegacy)
    );
}

#[test]
fn file_history_reports_every_step_at_which_the_path_changed() {
    let provider = rs_history();
    let history = file_history(&provider, MODULE, TARGET, GENERATED_FILE)
        .expect("the history walk succeeds");
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].change, store_diff::ChangeKind::Modified);
    assert_eq!(history[0].path, GENERATED_FILE);
}

#[test]
fn file_history_is_empty_for_a_path_the_trees_never_carried() {
    let provider = rs_history();
    let history =
        file_history(&provider, MODULE, TARGET, "missing.rs").expect("the history walk succeeds");
    assert_eq!(history, Vec::new());
}

#[test]
fn event_by_ordinal_finds_the_event_its_snapshot_committed() {
    let fixture = rs_clean();
    let event = event_by_ordinal(&fixture.provider, 1)
        .expect("the ordinal lookup succeeds")
        .expect("ordinal one is committed at head");
    assert_eq!(event.ordinal, 1);
    assert!(matches!(event.payload, EventPayload::Gen(_)));
}

#[test]
fn event_by_ordinal_is_none_beyond_the_head_sequence() {
    let fixture = rs_clean();
    assert_eq!(event_by_ordinal(&fixture.provider, 2), Ok(None));
}

#[test]
fn prompt_diff_of_a_concrete_event_matches_the_upstream_prompt_diff() {
    let fixture = rs_diff();
    let event = load_event(&fixture.provider, &fixture.event_head).expect("the head event loads");
    let diff = prompt_diff_of(&fixture.provider, &event).expect("the prompt diff succeeds");

    let old_index = load_block_index(&fixture.provider, &fixture.old_side.block_index)
        .expect("the old index loads");
    let new_index = load_block_index(&fixture.provider, &fixture.new_side.block_index)
        .expect("the new index loads");
    let expected = store_diff::diff_prompt(&old_index, PROMPT, &new_index, REWORDED_PROMPT);

    assert!(!diff.legacy_partial);
    assert_eq!(diff.changes, expected);
}

#[test]
fn prompt_diff_of_a_legacy_event_is_partial_with_no_changes() {
    let fixture = rs_legacy();
    let diff = prompt_diff_of(&fixture.provider, &fixture.legacy_event)
        .expect("the legacy prompt diff succeeds");
    assert!(diff.legacy_partial);
    assert_eq!(diff.changes, Vec::new());
}

#[test]
fn drift_baseline_returns_the_head_tree_root_and_object() {
    let fixture = rs_clean();
    let expected_tree =
        load_tree(&fixture.provider, &fixture.side.generated_tree).expect("the head tree loads");
    let baseline = drift_baseline(&fixture.provider, MODULE, TARGET).expect("a baseline exists");
    assert_eq!(baseline.generated_tree, fixture.side.generated_tree);
    assert_eq!(baseline.tree, expected_tree);
}

#[test]
fn drift_baseline_without_a_head_target_is_a_missing_object() {
    let fixture = rs_clean();
    assert_eq!(
        drift_baseline(&fixture.provider, MODULE, "typescript"),
        Err(ReduceError::MissingObject(fixture.side.state.clone()))
    );
}

#[test]
fn tree_at_returns_the_head_generated_tree() {
    let fixture = rs_clean();
    let tree = tree_at(&fixture.provider, MODULE, TARGET)
        .expect("the tree query succeeds")
        .expect("head carries a tree");
    assert_eq!(tree.entries.len(), 1);
    assert_eq!(tree.entries[0].name, GENERATED_FILE);
}

#[test]
fn tree_at_is_none_for_a_module_absent_from_head() {
    let fixture = rs_clean();
    assert_eq!(tree_at(&fixture.provider, "farewell", TARGET), Ok(None));
}

#[test]
fn move_records_collects_the_move_event_on_the_chain() {
    let fixture = rs_moved();
    let records = move_records(&fixture.provider, MODULE).expect("the chain walk succeeds");
    assert_eq!(records.len(), 1);
    assert!(matches!(records[0].payload, EventPayload::Move(_)));
}

#[test]
fn move_records_is_empty_on_a_chain_with_no_move() {
    let fixture = rs_clean();
    let records = move_records(&fixture.provider, MODULE).expect("the chain walk succeeds");
    assert_eq!(records, Vec::new());
}

#[test]
fn reword_chain_collects_the_reword_event_on_the_chain() {
    let fixture = rs_reword();
    let rewords = reword_chain(&fixture.provider, MODULE).expect("the chain walk succeeds");
    assert_eq!(rewords.len(), 1);
    assert!(matches!(rewords[0].payload, EventPayload::Reword(_)));
}

#[test]
fn reword_chain_is_empty_on_a_chain_with_no_reword() {
    let fixture = rs_clean();
    let rewords = reword_chain(&fixture.provider, MODULE).expect("the chain walk succeeds");
    assert_eq!(rewords, Vec::new());
}

#[test]
fn event_graph_marks_a_concrete_chain_as_materialized() {
    let fixture = rs_clean();
    let nodes = event_graph(&fixture.provider, MODULE).expect("the graph walk succeeds");
    assert_eq!(nodes.len(), 1);
    assert!(nodes[0].materialized);
}

#[test]
fn event_graph_marks_a_legacy_node_as_not_materialized() {
    let fixture = rs_legacy();
    let nodes = event_graph(&fixture.provider, MODULE).expect("the graph walk succeeds");
    assert_eq!(nodes.len(), 2);
    assert!(nodes[0].materialized);
    assert!(!nodes[1].materialized);
}

fn head_state_ref(fixture: &Fixture) -> StateRef {
    let event = load_event(&fixture.provider, &fixture.event_head).expect("the head event loads");
    event.state_after.expect("the head event carries an after state")
}

#[test]
fn state_view_resolves_the_head_state_for_its_target() {
    let fixture = rs_clean();
    let state = head_state_ref(&fixture);
    let view = state_view(&fixture.provider, Some(&state), TARGET).expect("the head state resolves");
    assert!(!view.legacy_partial);
    assert_eq!(view.prompt, "The greeting module.\n");
    assert_eq!(
        view.generated_tree,
        Some(fixture.side.generated_tree.clone())
    );
    let root = view
        .tree_objects
        .get(&fixture.side.generated_tree)
        .expect("the root tree is in the object map");
    assert_eq!(root.entries.len(), 1);
    assert_eq!(root.entries[0].name, GENERATED_FILE);
}

#[test]
fn state_view_over_an_absent_state_is_the_empty_prior() {
    let fixture = rs_clean();
    let view = state_view(&fixture.provider, None, TARGET).expect("an absent state resolves");
    assert!(!view.legacy_partial);
    assert_eq!(view.prompt, "");
    assert_eq!(view.prompt_blob, None);
    assert_eq!(view.generated_tree, None);
    assert_eq!(view.tree_objects, BTreeMap::new());
}

#[test]
fn state_view_over_an_unknown_state_is_partial_for_legacy() {
    let fixture = rs_clean();
    let view = state_view(&fixture.provider, Some(&StateRef::Unknown), TARGET)
        .expect("the unknown sentinel short-circuits");
    assert!(view.legacy_partial);
    assert_eq!(view.prompt, "");
    assert_eq!(view.prompt_blob, None);
    assert_eq!(view.generated_tree, None);
    assert_eq!(view.tree_objects, BTreeMap::new());
}

#[test]
fn state_view_over_a_target_absent_from_a_present_state_carries_no_tree() {
    let fixture = rs_clean();
    let state = head_state_ref(&fixture);
    let view = state_view(&fixture.provider, Some(&state), "typescript")
        .expect("the head state resolves");
    assert_eq!(view.prompt, "The greeting module.\n");
    assert_eq!(view.prompt_blob, Some(fixture.side.prompt_blob.clone()));
    assert_eq!(view.generated_tree, None);
    assert_eq!(view.tree_objects, BTreeMap::new());
}

#[test]
fn state_view_over_an_absent_state_object_is_a_missing_object() {
    let clean = rs_clean();
    let state = head_state_ref(&clean);
    let fixture = rs_clean_missing_state();
    assert_eq!(
        state_view(&fixture.provider, Some(&state), TARGET),
        Err(ReduceError::MissingObject(fixture.side.state.clone()))
    );
}

#[test]
fn event_node_round_trips_through_serde_json() {
    let fixture = rs_clean();
    let nodes = event_graph(&fixture.provider, MODULE).expect("the graph walk succeeds");
    let node = nodes[0].clone();
    let encoded = serde_json::to_string(&node).expect("a node serializes");
    let recovered: EventNode = serde_json::from_str(&encoded).expect("a node deserializes");
    assert_eq!(recovered, node);
}

#[test]
fn a_query_over_an_absent_module_state_is_a_missing_object() {
    let fixture = rs_clean_missing_state();
    let observed = matching(&fixture.side);
    let result = classify(&fixture.provider, MODULE, TARGET, &observed);
    assert!(matches!(result, Err(ReduceError::MissingObject(_))));
}

#[test]
fn a_query_over_an_unverifiable_head_is_a_corrupt_object() {
    let fixture = rs_clean_corrupt_head();
    let observed = matching(&fixture.side);
    let result = classify(&fixture.provider, MODULE, TARGET, &observed);
    assert!(matches!(result, Err(ReduceError::CorruptObject(_))));
}

#[test]
fn classify_over_a_nonzero_absent_event_head_is_a_missing_object() {
    let fixture = rs_clean_missing_event();
    let observed = matching(&fixture.side);
    let result = classify(&fixture.provider, MODULE, TARGET, &observed);
    assert!(matches!(result, Err(ReduceError::MissingObject(_))));
}

#[test]
fn event_graph_over_a_nonzero_absent_event_head_is_a_missing_object() {
    let fixture = rs_clean_missing_event();
    let result = event_graph(&fixture.provider, MODULE);
    assert!(matches!(result, Err(ReduceError::MissingObject(_))));
}

#[test]
fn event_by_ordinal_over_a_nonzero_absent_event_head_is_a_missing_object() {
    let fixture = rs_clean_missing_event();
    let result = event_by_ordinal(&fixture.provider, 1);
    assert!(matches!(result, Err(ReduceError::MissingObject(_))));
}

#[test]
fn observed_serializes_only_its_present_fields() {
    let observed = Observed {
        prompt_blob: Some(OTHER_PROMPT_HASH.to_string()),
        generated_tree: None,
    };
    let canonical = store_hash::canonical_json(
        &serde_json::to_value(&observed).expect("an observation serializes"),
    );
    assert_eq!(
        String::from_utf8(canonical).expect("canonical JSON is UTF-8"),
        format!("{{\"promptBlob\":\"{OTHER_PROMPT_HASH}\"}}\n")
    );
}

#[test]
fn a_head_referent_read_of_the_wrong_kind_is_a_corrupt_object() {
    let fixture = rs_clean();
    let result = load_tree(&fixture.provider, &fixture.side.prompt_blob);
    assert_eq!(
        result,
        Err(ReduceError::CorruptObject(fixture.side.prompt_blob.clone()))
    );
}

#[test]
fn the_event_head_of_a_fixture_resolves_to_its_own_event() {
    let fixture = rs_clean();
    let event = load_event(&fixture.provider, &fixture.event_head).expect("the head event loads");
    assert_eq!(event.ordinal, 1);
}

#[test]
fn a_corrupt_object_error_displays_its_bare_line() {
    assert_eq!(
        ReduceError::CorruptObject("abc".to_string()).to_string(),
        "corrupt store object abc"
    );
}

#[test]
fn a_missing_object_error_displays_its_bare_line() {
    assert_eq!(
        ReduceError::MissingObject("abc".to_string()).to_string(),
        "missing store object abc"
    );
}

#[test]
fn an_unsupported_for_legacy_error_displays_its_bare_line() {
    assert_eq!(
        ReduceError::UnsupportedForLegacy.to_string(),
        "query unsupported across a legacy state boundary"
    );
}
