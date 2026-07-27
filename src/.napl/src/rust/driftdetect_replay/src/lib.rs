//! Reconstructing a generated file's baseline from the content-addressed store.
//!
//! The store-backed baseline-reconstruction core of the generation-time drift
//! detector: given a read handle on the store, a module, a target, and one
//! generated file's path, resolve the exact content the toolchain last wrote as
//! the blob the head generated tree names at that path. During the store
//! transition the journal-era replay entry is preserved alongside it. Pure
//! relative to the provider's contents: no filesystem of its own, no clock, no
//! randomness. The I/O shell reads the current file off disk and diffs it
//! against the baseline this module returns.

use schemas_journal::JournalEntry;
use store_hash::ObjectKind;
use store_reduce::{ObjectProvider, ReduceError};
use store_tree::{EntryKind, Tree};

fn read_payload<P: ObjectProvider>(
    provider: &P,
    name: &str,
    kind: ObjectKind,
) -> Result<Vec<u8>, ReduceError> {
    let bytes = provider
        .object_bytes(name)
        .ok_or_else(|| ReduceError::MissingObject(name.to_string()))?;
    let verified = store_hash::verify_object(name, &bytes)
        .map_err(|_| ReduceError::CorruptObject(name.to_string()))?;
    if verified.kind != kind {
        return Err(ReduceError::CorruptObject(name.to_string()));
    }
    Ok(verified.payload)
}

fn load_subtree<P: ObjectProvider>(provider: &P, name: &str) -> Result<Tree, ReduceError> {
    let payload = read_payload(provider, name, ObjectKind::Tree)?;
    let value: serde_json::Value = serde_json::from_slice(&payload)
        .map_err(|_| ReduceError::CorruptObject(name.to_string()))?;
    store_tree::validate_tree(value).map_err(|_| ReduceError::CorruptObject(name.to_string()))
}

/// Resolve the baseline content of the generated file at `path`, a path
/// relative to the head generated tree of `module` and `target`, as the exact
/// bytes of the blob that tree names. `Ok(None)` when there is no generated
/// tree for the target or no such leaf in it; a missing or corrupt object below
/// the head tree root is a `ReduceError`.
pub fn baseline_file_content<P: ObjectProvider>(
    provider: &P,
    module: &str,
    target: &str,
    path: &str,
) -> Result<Option<String>, ReduceError> {
    let Some(root) = store_reduce::tree_at(provider, module, target)? else {
        return Ok(None);
    };
    let components: Vec<&str> = path.split('/').collect();
    if components.iter().any(|component| component.is_empty()) {
        return Ok(None);
    }
    let (leaf, dirs) = components
        .split_last()
        .expect("a split path has at least one component");

    let mut level = root;
    for dir in dirs {
        let Some(entry) = level
            .entries
            .iter()
            .find(|entry| entry.name == **dir && entry.kind == EntryKind::Dir)
        else {
            return Ok(None);
        };
        let hash = entry.hash.clone();
        level = load_subtree(provider, &hash)?;
    }

    let Some(entry) = level
        .entries
        .iter()
        .find(|entry| entry.name == *leaf && entry.kind == EntryKind::File)
    else {
        return Ok(None);
    };
    let payload = read_payload(provider, &entry.hash, ObjectKind::Blob)?;
    String::from_utf8(payload)
        .map(Some)
        .map_err(|_| ReduceError::CorruptObject(entry.hash.clone()))
}

/// Replay the patches recorded for `file_path` across `entries`, oldest gen
/// first, returning the reconstructed content or `None` if no entry ever
/// touched `file_path`.
pub fn reconstruct_file_content(entries: &[JournalEntry], file_path: &str) -> Option<String> {
    let mut ordered: Vec<&JournalEntry> = entries.iter().collect();
    ordered.sort_by_key(|entry| entry.gen);

    let mut content: Option<String> = None;
    for entry in ordered {
        if let Some(file) = entry.files.iter().find(|f| f.path == file_path) {
            let base = content.unwrap_or_default();
            let hunks = text_diff::parse_hunks(&file.patch);
            content = Some(text_diff::apply_hunks(&base, &hunks));
        }
    }
    content
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use schemas_journal::{JournalFile, JournalMode};
    use serde_json::Value;
    use store_objects::{
        Event, EventPayload, GenFields, GenMode, GenOutcome, ModuleState, RootEntry, Snapshot,
        StateRef, TargetArtifacts,
    };

    use super::*;

    const MODULE: &str = "greeting";
    const TARGET: &str = "rust";
    const FLAT_PATH: &str = "greeting.rs";
    const FLAT_BODY: &str = "pub fn greet() {}\n";
    const NESTED_PATH: &str = "src/lib.rs";
    const NESTED_BODY: &str = "pub fn lib() {}\n";
    const GENESIS_SENTINEL: &str =
        "0000000000000000000000000000000000000000000000000000000000000000";
    const TIMESTAMP: &str = "2026-07-26T00:00:00Z";
    const ENGINE: &str = "napl-test";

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

    impl Builder {
        fn publish(&mut self, kind: ObjectKind, payload: Vec<u8>) -> String {
            let name = store_hash::object_name(kind, &payload);
            self.objects
                .insert(name.clone(), store_hash::envelope_bytes(kind, &payload));
            name
        }

        fn publish_json(&mut self, kind: ObjectKind, value: &Value) -> String {
            self.publish(kind, store_hash::canonical_json(value))
        }
    }

    struct Built {
        objects: BTreeMap<String, Vec<u8>>,
        head: String,
        file_blob: String,
        tree: store_tree::BuiltTree,
    }

    fn gen_event(builder: &mut Builder, state: &str) -> String {
        let task_bundle = builder.publish(ObjectKind::Blob, b"task bundle\n".to_vec());
        let event = Event {
            parents: Vec::new(),
            module: MODULE.to_string(),
            target: Some(TARGET.to_string()),
            ordinal: 1,
            timestamp: TIMESTAMP.to_string(),
            engine: ENGINE.to_string(),
            state_before: None,
            state_after: Some(StateRef::State(state.to_string())),
            payload: EventPayload::Gen(GenFields {
                mode: GenMode::Full,
                outcome: GenOutcome::Ok,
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

    fn head_store(path: &str, body: &str, event_head: Option<&str>) -> Built {
        let mut builder = Builder {
            objects: BTreeMap::new(),
        };
        let file_blob = builder.publish(ObjectKind::Blob, body.as_bytes().to_vec());
        let tree = store_tree::build_tree(&[store_tree::TreeFile {
            path: path.to_string(),
            hash: file_blob.clone(),
            mode: store_tree::FILE_MODE,
        }])
        .expect("the one-file tree builds");
        for level in tree.objects.values() {
            builder.publish_json(
                ObjectKind::Tree,
                &serde_json::to_value(level).expect("a tree serializes"),
            );
        }

        let prompt_blob = builder.publish(ObjectKind::Blob, b"the greeting module\n".to_vec());
        let block_index = builder.publish(ObjectKind::Blob, b"the block index\n".to_vec());
        let state = builder.publish_json(
            ObjectKind::ModuleState,
            &serde_json::to_value(ModuleState {
                prompt_blob,
                block_index,
                mapl: None,
                ir: None,
                targets: BTreeMap::from([(
                    TARGET.to_string(),
                    TargetArtifacts {
                        generated_tree: tree.root.clone(),
                        attribution: None,
                    },
                )]),
            })
            .expect("a module state serializes"),
        );
        let event_head = match event_head {
            Some(name) => name.to_string(),
            None => gen_event(&mut builder, &state),
        };
        let head = builder.publish_json(
            ObjectKind::Snapshot,
            &serde_json::to_value(Snapshot {
                parents: vec![GENESIS_SENTINEL.to_string()],
                seq: 1,
                root: BTreeMap::from([(
                    MODULE.to_string(),
                    RootEntry {
                        module_state: state,
                        event_head,
                    },
                )]),
            })
            .expect("a snapshot serializes"),
        );

        Built {
            objects: builder.objects,
            head,
            file_blob,
            tree,
        }
    }

    fn subtree_hash(built: &Built, name: &str) -> String {
        built
            .tree
            .objects
            .get(&built.tree.root)
            .expect("the root tree was built")
            .entries
            .iter()
            .find(|entry| entry.name == name && entry.kind == EntryKind::Dir)
            .expect("the root tree names that directory")
            .hash
            .clone()
    }

    fn provider(built: Built) -> MapProvider {
        MapProvider {
            objects: built.objects,
            head: Some(built.head),
        }
    }

    fn rb_clean() -> MapProvider {
        provider(head_store(FLAT_PATH, FLAT_BODY, None))
    }

    fn rb_nested() -> MapProvider {
        provider(head_store(NESTED_PATH, NESTED_BODY, None))
    }

    fn rb_no_head() -> MapProvider {
        MapProvider {
            objects: BTreeMap::new(),
            head: None,
        }
    }

    fn rb_current_only() -> MapProvider {
        provider(head_store(FLAT_PATH, FLAT_BODY, Some(GENESIS_SENTINEL)))
    }

    fn rb_missing_subtree() -> (MapProvider, String) {
        let mut built = head_store(NESTED_PATH, NESTED_BODY, None);
        let hash = subtree_hash(&built, "src");
        built.objects.remove(&hash);
        (provider(built), hash)
    }

    fn rb_missing_blob() -> (MapProvider, String) {
        let mut built = head_store(FLAT_PATH, FLAT_BODY, None);
        let hash = built.file_blob.clone();
        built.objects.remove(&hash);
        (provider(built), hash)
    }

    fn rb_corrupt_blob() -> (MapProvider, String) {
        let mut built = head_store(FLAT_PATH, FLAT_BODY, None);
        let hash = built.file_blob.clone();
        built.objects.insert(
            hash.clone(),
            store_hash::envelope_bytes(ObjectKind::Blob, b"pub fn other() {}\n"),
        );
        (provider(built), hash)
    }

    #[test]
    fn flat_baseline_is_the_head_tree_blob() {
        let provider = rb_clean();
        assert_eq!(
            baseline_file_content(&provider, MODULE, TARGET, "greeting.rs"),
            Ok(Some("pub fn greet() {}\n".to_string()))
        );
    }

    #[test]
    fn nested_baseline_is_the_leaf_blob_through_the_subtree() {
        let provider = rb_nested();
        assert_eq!(
            baseline_file_content(&provider, MODULE, TARGET, "src/lib.rs"),
            Ok(Some("pub fn lib() {}\n".to_string()))
        );
    }

    #[test]
    fn absent_path_has_no_baseline() {
        let provider = rb_clean();
        assert_eq!(
            baseline_file_content(&provider, MODULE, TARGET, "missing.rs"),
            Ok(None)
        );
    }

    #[test]
    fn parent_component_that_is_not_a_directory_has_no_baseline() {
        let provider = rb_nested();
        assert_eq!(
            baseline_file_content(&provider, MODULE, TARGET, "greeting.rs/inner.rs"),
            Ok(None)
        );
    }

    #[test]
    fn absent_module_has_no_baseline() {
        let provider = rb_clean();
        assert_eq!(
            baseline_file_content(&provider, "farewell", TARGET, "greeting.rs"),
            Ok(None)
        );
    }

    #[test]
    fn absent_target_has_no_baseline() {
        let provider = rb_clean();
        assert_eq!(
            baseline_file_content(&provider, MODULE, "typescript", "greeting.rs"),
            Ok(None)
        );
    }

    #[test]
    fn no_head_has_no_baseline() {
        let provider = rb_no_head();
        assert_eq!(
            baseline_file_content(&provider, MODULE, TARGET, "greeting.rs"),
            Ok(None)
        );
    }

    #[test]
    fn current_state_only_baseline_is_the_head_tree_blob() {
        let provider = rb_current_only();
        assert_eq!(
            baseline_file_content(&provider, MODULE, TARGET, "greeting.rs"),
            Ok(Some("pub fn greet() {}\n".to_string()))
        );
    }

    #[test]
    fn missing_subtree_is_a_missing_object() {
        let (provider, hash) = rb_missing_subtree();
        assert_eq!(
            baseline_file_content(&provider, MODULE, TARGET, "src/lib.rs"),
            Err(ReduceError::MissingObject(hash))
        );
    }

    #[test]
    fn missing_blob_is_a_missing_object() {
        let (provider, hash) = rb_missing_blob();
        assert_eq!(
            baseline_file_content(&provider, MODULE, TARGET, "greeting.rs"),
            Err(ReduceError::MissingObject(hash))
        );
    }

    #[test]
    fn corrupt_blob_is_a_corrupt_object() {
        let (provider, hash) = rb_corrupt_blob();
        assert_eq!(
            baseline_file_content(&provider, MODULE, TARGET, "greeting.rs"),
            Err(ReduceError::CorruptObject(hash))
        );
    }

    fn entry(gen: i64, path: &str, before: &str, after: &str) -> JournalEntry {
        JournalEntry {
            gen,
            timestamp: "2024-01-01T00:00:00Z".to_string(),
            module: "m".to_string(),
            target: "t".to_string(),
            prompt_hash: "h".to_string(),
            prompt_diff: "".to_string(),
            mode: JournalMode::Full,
            files: vec![JournalFile {
                path: path.to_string(),
                patch: text_diff::unified_diff(before, after),
                hash_before: None,
                hash_after: "h".to_string(),
            }],
        }
    }

    #[test]
    fn replays_two_patches_in_gen_order() {
        let entries = vec![
            entry(1, "a.rs", "", "line one"),
            entry(2, "a.rs", "line one", "line one\nline two"),
        ];
        assert_eq!(
            reconstruct_file_content(&entries, "a.rs"),
            Some("line one\nline two".to_string())
        );
    }

    #[test]
    fn sorts_out_of_order_entries_without_mutating_input() {
        let entries = vec![
            entry(2, "a.rs", "line one", "line one\nline two"),
            entry(1, "a.rs", "", "line one"),
        ];
        let original = entries.clone();
        assert_eq!(
            reconstruct_file_content(&entries, "a.rs"),
            Some("line one\nline two".to_string())
        );
        assert_eq!(entries, original);
    }

    #[test]
    fn returns_none_for_untouched_path() {
        let entries = vec![entry(1, "a.rs", "", "line one")];
        assert_eq!(reconstruct_file_content(&entries, "b.rs"), None);
    }

    #[test]
    fn ignores_files_from_other_entries_with_different_paths() {
        let mut e1 = entry(1, "a.rs", "", "content a");
        e1.files.push(JournalFile {
            path: "b.rs".to_string(),
            patch: text_diff::unified_diff("", "content b"),
            hash_before: None,
            hash_after: "h".to_string(),
        });
        let entries = vec![e1];
        assert_eq!(
            reconstruct_file_content(&entries, "a.rs"),
            Some("content a".to_string())
        );
        assert_eq!(
            reconstruct_file_content(&entries, "b.rs"),
            Some("content b".to_string())
        );
    }

    #[test]
    fn three_entries_apply_in_ascending_gen_order() {
        let entries = vec![
            entry(3, "a.rs", "v1\nv2", "v1\nv2\nv3"),
            entry(1, "a.rs", "", "v1"),
            entry(2, "a.rs", "v1", "v1\nv2"),
        ];
        assert_eq!(
            reconstruct_file_content(&entries, "a.rs"),
            Some("v1\nv2\nv3".to_string())
        );
    }
}
