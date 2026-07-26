//! Per-prompt status classification across the map-to-store transition.
//!
//! This carries the CLI's status classifier across the journal-and-map to
//! content-addressed-store transition, holding both classifiers side by side
//! during the switch window. The journal-era `classify` reads the recorded
//! module map and compares `hash::content_hash` values; the store-era
//! `classify_at_head` reads the module's authoritative state at HEAD through
//! the store's derived-view reducer and compares the on-disk files against the
//! exact head-recorded blobs. Both decide a prompt's status, clean, drifted,
//! unattributed, or prompt-stale, and both read generated files off disk to
//! detail which one drifted, so this is an I/O shell. The status enum and its
//! one-line rendering live in `statusclass_render`; the frontmatter parse stays
//! in the caller, which passes the already-parsed `module` and declared
//! `targets`.

use hash::content_hash;
use schemas_map::NaplMap;
use statusclass_render::{FileStatus, StatusEntry};
use std::fs;
use std::path::Path;
use store_hash::ObjectKind;
use store_reduce::{Classification, Observed, ReduceError};

const DIR_KIND: &str = "dir";

/// Classify one prompt against the module's authoritative state at HEAD and the
/// generated files on disk.
///
/// `rel_path` is the prompt path relative to the project root and becomes the
/// entry's `file`; `observe` answers, for one target, the store tree name of
/// that target's current on-disk generated tree. The `Err` string is the bare
/// I/O or store error message, which the CLI shell maps into its own error type
/// unchanged.
pub fn classify_at_head<P: store_reduce::ObjectProvider>(
    provider: &P,
    root: &Path,
    rel_path: &str,
    module: &str,
    targets: &[String],
    observe: &dyn Fn(&str) -> Result<Option<String>, String>,
) -> Result<StatusEntry, String> {
    if store_reduce::prompt_bytes_at_head(provider, module)
        .map_err(reduce_message)?
        .is_none()
    {
        return Ok(entry(rel_path, FileStatus::PromptStale, "never generated"));
    }

    let prompt_blob = read_optional(&root.join(rel_path))?
        .map(|bytes| store_hash::object_name(ObjectKind::Blob, &bytes));

    let mut classified = Vec::with_capacity(targets.len());
    for target in targets {
        let observed = Observed {
            prompt_blob: prompt_blob.clone(),
            generated_tree: observe(target)?,
        };
        let classification =
            store_reduce::classify(provider, module, target, &observed).map_err(reduce_message)?;
        classified.push((target.as_str(), classification));
    }

    for (target, classification) in &classified {
        if *classification == Classification::Drifted {
            return drift_entry(provider, root, rel_path, module, target);
        }
    }

    for (target, classification) in &classified {
        if *classification == Classification::Unattributed {
            return Ok(entry(
                rel_path,
                FileStatus::Unattributed,
                &format!("generated files lack prompt attribution — run napl gen {target} --force"),
            ));
        }
    }

    for (target, classification) in &classified {
        match classification {
            Classification::NeverGenerated => {
                return Ok(entry(
                    rel_path,
                    FileStatus::PromptStale,
                    &format!("{target}: not generated"),
                ))
            }
            Classification::PromptStale => {
                return Ok(entry(
                    rel_path,
                    FileStatus::PromptStale,
                    "prompt changed since gen",
                ))
            }
            _ => {}
        }
    }

    Ok(entry(rel_path, FileStatus::Clean, ""))
}

fn reduce_message(error: ReduceError) -> String {
    format!("{error:?}")
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

fn head_tree_files<P: store_reduce::ObjectProvider>(
    provider: &P,
    tree: &serde_json::Value,
    prefix: &str,
    files: &mut Vec<(String, String)>,
) -> Result<(), String> {
    let entries = tree
        .get("entries")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| corrupt_message(prefix))?;
    for tree_entry in entries {
        let name = tree_entry
            .get("name")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| corrupt_message(prefix))?;
        let hash = tree_entry
            .get("hash")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| corrupt_message(prefix))?;
        let kind = tree_entry
            .get("kind")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| corrupt_message(prefix))?;
        let path = if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix}/{name}")
        };
        if kind == DIR_KIND {
            let subtree = load_subtree(provider, hash)?;
            head_tree_files(provider, &subtree, &path, files)?;
        } else {
            files.push((path, hash.to_string()));
        }
    }
    Ok(())
}

fn corrupt_message(name: &str) -> String {
    reduce_message(ReduceError::CorruptObject(name.to_string()))
}

fn load_subtree<P: store_reduce::ObjectProvider>(
    provider: &P,
    name: &str,
) -> Result<serde_json::Value, String> {
    let bytes = provider
        .object_bytes(name)
        .ok_or_else(|| reduce_message(ReduceError::MissingObject(name.to_string())))?;
    let verified = store_hash::verify_object(name, &bytes).map_err(|_| corrupt_message(name))?;
    if verified.kind != ObjectKind::Tree {
        return Err(corrupt_message(name));
    }
    serde_json::from_slice(&verified.payload).map_err(|_| corrupt_message(name))
}

fn drift_entry<P: store_reduce::ObjectProvider>(
    provider: &P,
    root: &Path,
    rel_path: &str,
    module: &str,
    target: &str,
) -> Result<StatusEntry, String> {
    let mut files = Vec::new();
    if let Some(tree) = store_reduce::tree_at(provider, module, target).map_err(reduce_message)? {
        let value = serde_json::to_value(&tree).map_err(|_| corrupt_message(target))?;
        head_tree_files(provider, &value, "", &mut files)?;
    }

    for (tree_path, _) in &files {
        let file_path = format!(".napl/src/{target}/{tree_path}");
        if !root.join(&file_path).exists() {
            return Ok(entry(
                rel_path,
                FileStatus::Drift,
                &format!("{target}: {file_path} is missing"),
            ));
        }
    }

    for (tree_path, recorded) in &files {
        let file_path = format!(".napl/src/{target}/{tree_path}");
        let bytes = fs::read(root.join(&file_path)).map_err(|error| error.to_string())?;
        if store_hash::object_name(ObjectKind::Blob, &bytes) != *recorded {
            return Ok(entry(
                rel_path,
                FileStatus::Drift,
                &format!("{target}: {file_path} was edited"),
            ));
        }
    }

    Ok(entry(rel_path, FileStatus::Drift, ""))
}

/// Classify one prompt against the map and the generated files on disk.
///
/// `rel_path` is the prompt path relative to the project root and becomes the
/// entry's `file`; `raw` is the prompt's whole text, whose hash is compared
/// against the hash recorded at generation. The `Err` string is the bare I/O
/// error message, which the CLI shell maps into its own error type unchanged.
pub fn classify(
    root: &Path,
    rel_path: &str,
    raw: &str,
    module: &str,
    targets: &[String],
    map: &NaplMap,
) -> Result<StatusEntry, String> {
    let prompt_hash = content_hash(raw);
    let Some(record) = map.prompts.get(module) else {
        return Ok(entry(rel_path, FileStatus::PromptStale, "never generated"));
    };

    for (target, target_record) in record.targets.iter() {
        if target_record.unattributed == Some(true) {
            continue;
        }
        for file_path in &target_record.files {
            let absolute = root.join(file_path);
            if !absolute.exists() {
                return Ok(entry(
                    rel_path,
                    FileStatus::Drift,
                    &format!("{target}: {file_path} is missing"),
                ));
            }
            let content = fs::read_to_string(&absolute).map_err(|err| err.to_string())?;
            let recorded = map.files.get(file_path).map(|file| file.hash.as_str());
            if recorded != Some(content_hash(&content).as_str()) {
                return Ok(entry(
                    rel_path,
                    FileStatus::Drift,
                    &format!("{target}: {file_path} was edited"),
                ));
            }
        }
    }

    for (target, target_record) in record.targets.iter() {
        if target_record.unattributed == Some(true) {
            return Ok(entry(
                rel_path,
                FileStatus::Unattributed,
                &format!("generated files lack prompt attribution — run napl gen {target} --force"),
            ));
        }
    }

    for target in targets {
        let Some(target_record) = record.targets.get(target) else {
            return Ok(entry(
                rel_path,
                FileStatus::PromptStale,
                &format!("{target}: not generated"),
            ));
        };
        if target_record.prompt_hash_at_gen.as_deref() != Some(prompt_hash.as_str()) {
            return Ok(entry(
                rel_path,
                FileStatus::PromptStale,
                "prompt changed since gen",
            ));
        }
    }

    Ok(entry(rel_path, FileStatus::Clean, ""))
}

fn entry(rel_path: &str, status: FileStatus, detail: &str) -> StatusEntry {
    StatusEntry {
        file: rel_path.to_string(),
        status,
        detail: detail.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use schemas_map::{empty_map, FileRecord, PromptRecord, PromptTargetRecord};
    use std::path::PathBuf;
    use std::process;

    struct TmpDir {
        path: PathBuf,
    }

    impl TmpDir {
        fn new(tag: &str) -> TmpDir {
            let mut path = std::env::temp_dir();
            path.push(format!("statusclass_io-{}-{}", process::id(), tag));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            TmpDir { path }
        }

        fn write(&self, rel: &str, content: &str) {
            let target = self.path.join(rel);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(&target, content).unwrap();
        }
    }

    impl Drop for TmpDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    const RAW: &str = "# greeting\n\nSay hello.\n";
    const GENERATED: &str = "export const greet = () => 'hi';\n";
    const FILE_PATH: &str = "src/ts/greeting.ts";

    fn target_record(
        files: &[&str],
        unattributed: Option<bool>,
        hash_at_gen: &str,
    ) -> PromptTargetRecord {
        PromptTargetRecord {
            prompt_hash_at_gen: Some(hash_at_gen.to_string()),
            files: files.iter().map(|f| f.to_string()).collect(),
            unattributed,
        }
    }

    fn map_with(target: PromptTargetRecord, file_hash: Option<&str>) -> NaplMap {
        let mut map = empty_map();
        let mut record = PromptRecord {
            module: "greeting".to_string(),
            prompt_hash: content_hash(RAW),
            declared_targets: vec!["ts".to_string()],
            targets: Default::default(),
        };
        record.targets.insert("ts".to_string(), target);
        map.prompts.insert("greeting".to_string(), record);
        if let Some(hash) = file_hash {
            map.files.insert(
                FILE_PATH.to_string(),
                FileRecord {
                    target: "ts".to_string(),
                    hash: hash.to_string(),
                    prompts: vec!["greeting".to_string()],
                },
            );
        }
        map
    }

    fn classify_in(dir: &TmpDir, map: &NaplMap) -> StatusEntry {
        classify(
            &dir.path,
            "examples/greeting.napl",
            RAW,
            "greeting",
            &["ts".to_string()],
            map,
        )
        .unwrap()
    }

    #[test]
    fn unknown_module_is_never_generated() {
        let entry = classify(
            Path::new("/nonexistent-root"),
            "examples/greeting.napl",
            RAW,
            "greeting",
            &["ts".to_string()],
            &empty_map(),
        )
        .unwrap();
        assert_eq!(entry.file, "examples/greeting.napl");
        assert_eq!(entry.status, FileStatus::PromptStale);
        assert_eq!(entry.detail, "never generated");
    }

    #[test]
    fn matching_hashes_are_clean() {
        let dir = TmpDir::new("clean");
        dir.write(FILE_PATH, GENERATED);
        let map = map_with(
            target_record(&[FILE_PATH], None, &content_hash(RAW)),
            Some(&content_hash(GENERATED)),
        );
        let entry = classify_in(&dir, &map);
        assert_eq!(entry.status, FileStatus::Clean);
        assert_eq!(entry.detail, "");
    }

    #[test]
    fn missing_generated_file_is_drift() {
        let dir = TmpDir::new("missing");
        let map = map_with(
            target_record(&[FILE_PATH], None, &content_hash(RAW)),
            Some(&content_hash(GENERATED)),
        );
        let entry = classify_in(&dir, &map);
        assert_eq!(entry.status, FileStatus::Drift);
        assert_eq!(entry.detail, "ts: src/ts/greeting.ts is missing");
    }

    #[test]
    fn edited_generated_file_is_drift() {
        let dir = TmpDir::new("edited");
        dir.write(FILE_PATH, "export const greet = () => 'edited';\n");
        let map = map_with(
            target_record(&[FILE_PATH], None, &content_hash(RAW)),
            Some(&content_hash(GENERATED)),
        );
        let entry = classify_in(&dir, &map);
        assert_eq!(entry.status, FileStatus::Drift);
        assert_eq!(entry.detail, "ts: src/ts/greeting.ts was edited");
    }

    #[test]
    fn unrecorded_generated_file_is_drift() {
        let dir = TmpDir::new("unrecorded");
        dir.write(FILE_PATH, GENERATED);
        let map = map_with(target_record(&[FILE_PATH], None, &content_hash(RAW)), None);
        let entry = classify_in(&dir, &map);
        assert_eq!(entry.status, FileStatus::Drift);
        assert_eq!(entry.detail, "ts: src/ts/greeting.ts was edited");
    }

    #[test]
    fn unattributed_target_skips_the_drift_check_and_reports_attribution() {
        let dir = TmpDir::new("unattributed");
        let map = map_with(
            target_record(&[FILE_PATH], Some(true), &content_hash(RAW)),
            None,
        );
        let entry = classify_in(&dir, &map);
        assert_eq!(entry.status, FileStatus::Unattributed);
        assert_eq!(
            entry.detail,
            "generated files lack prompt attribution — run napl gen ts --force"
        );
    }

    #[test]
    fn changed_prompt_is_stale() {
        let dir = TmpDir::new("stale");
        dir.write(FILE_PATH, GENERATED);
        let map = map_with(
            target_record(&[FILE_PATH], None, &content_hash("# greeting\n\nSay hi.\n")),
            Some(&content_hash(GENERATED)),
        );
        let entry = classify_in(&dir, &map);
        assert_eq!(entry.status, FileStatus::PromptStale);
        assert_eq!(entry.detail, "prompt changed since gen");
    }

    #[test]
    fn declared_target_absent_from_the_record_is_stale() {
        let dir = TmpDir::new("not-generated");
        dir.write(FILE_PATH, GENERATED);
        let map = map_with(
            target_record(&[FILE_PATH], None, &content_hash(RAW)),
            Some(&content_hash(GENERATED)),
        );
        let entry = classify(
            &dir.path,
            "examples/greeting.napl",
            RAW,
            "greeting",
            &["ts".to_string(), "rust".to_string()],
            &map,
        )
        .unwrap();
        assert_eq!(entry.status, FileStatus::PromptStale);
        assert_eq!(entry.detail, "rust: not generated");
    }

    #[test]
    fn drift_wins_over_a_changed_prompt() {
        let dir = TmpDir::new("drift-precedence");
        let map = map_with(
            target_record(&[FILE_PATH], None, "some-older-prompt-hash"),
            Some(&content_hash(GENERATED)),
        );
        let entry = classify_in(&dir, &map);
        assert_eq!(entry.status, FileStatus::Drift);
    }

    #[test]
    fn io_error_is_propagated_as_its_display_string() {
        let dir = TmpDir::new("io-error");
        fs::create_dir_all(dir.path.join(FILE_PATH)).unwrap();
        let map = map_with(
            target_record(&[FILE_PATH], None, &content_hash(RAW)),
            Some(&content_hash(GENERATED)),
        );
        let err = classify(
            &dir.path,
            "examples/greeting.napl",
            RAW,
            "greeting",
            &["ts".to_string()],
            &map,
        )
        .unwrap_err();
        assert!(!err.is_empty());
    }

    use serde_json::{json, Map, Value};
    use std::collections::BTreeMap;

    const MODULE: &str = "greeting";
    const PROMPT: &str = "The greeting module.\n";
    const PROMPT_REL: &str = "src/greeting.napl";
    const TREE_PATH: &str = "greeting/src/lib.rs";
    const DISK_PATH: &str = ".napl/src/rust/greeting/src/lib.rs";
    const GENERATED_BODY: &str = "pub fn greeting() {}\n";
    const EDITED_BODY: &str = "pub fn greeting() { }\n";
    const ZERO_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";
    const OTHER_TREE: &str = "2222222222222222222222222222222222222222222222222222222222222222";
    const FILE_MODE: u32 = 0o100644;
    const DIR_MODE: u32 = 0o040000;
    const TIMESTAMP: &str = "2026-07-26T00:00:00Z";
    const ENGINE: &str = "napl-test";

    struct MapProvider {
        objects: BTreeMap<String, Vec<u8>>,
        head: Option<String>,
    }

    impl store_reduce::ObjectProvider for MapProvider {
        fn object_bytes(&self, hash: &str) -> Option<Vec<u8>> {
            self.objects.get(hash).cloned()
        }

        fn head_snapshot_hash(&self) -> Option<String> {
            self.head.clone()
        }
    }

    struct StoreFixture {
        provider: MapProvider,
        dir: TmpDir,
        observed: BTreeMap<String, Option<String>>,
    }

    fn publish(
        objects: &mut BTreeMap<String, Vec<u8>>,
        kind: ObjectKind,
        payload: &[u8],
    ) -> String {
        let name = store_hash::object_name(kind, payload);
        objects.insert(name.clone(), store_hash::envelope_bytes(kind, payload));
        name
    }

    fn publish_json(
        objects: &mut BTreeMap<String, Vec<u8>>,
        kind: ObjectKind,
        value: &Value,
    ) -> String {
        publish(objects, kind, &store_hash::canonical_json(value))
    }

    fn publish_head_tree(objects: &mut BTreeMap<String, Vec<u8>>) -> String {
        let file_blob = publish(objects, ObjectKind::Blob, GENERATED_BODY.as_bytes());
        let mut components: Vec<&str> = TREE_PATH.split('/').collect();
        let file_name = components.pop().expect("the tree path names a file");
        let mut level = publish_json(
            objects,
            ObjectKind::Tree,
            &json!({
                "entries": [
                    {"name": file_name, "kind": "file", "hash": file_blob, "mode": FILE_MODE}
                ]
            }),
        );
        while let Some(dir_name) = components.pop() {
            level = publish_json(
                objects,
                ObjectKind::Tree,
                &json!({
                    "entries": [
                        {"name": dir_name, "kind": "dir", "hash": level, "mode": DIR_MODE}
                    ]
                }),
            );
        }
        level
    }

    fn publish_head(
        objects: &mut BTreeMap<String, Vec<u8>>,
        targets: &[(&str, bool)],
        genesis: bool,
    ) -> (String, String) {
        let prompt_blob = publish(objects, ObjectKind::Blob, PROMPT.as_bytes());
        let block_index = publish(objects, ObjectKind::Blob, b"block index\n");
        let attribution = publish(objects, ObjectKind::Blob, b"attribution\n");
        let tree_root = publish_head_tree(objects);

        let mut target_map = Map::new();
        for (name, attributed) in targets {
            let mut artifacts = Map::new();
            artifacts.insert("generatedTree".to_string(), json!(tree_root));
            if *attributed {
                artifacts.insert("attribution".to_string(), json!(attribution));
            }
            target_map.insert((*name).to_string(), Value::Object(artifacts));
        }
        let state_value = json!({
            "promptBlob": prompt_blob,
            "blockIndex": block_index,
            "targets": Value::Object(target_map),
        });
        let state = publish_json(objects, ObjectKind::ModuleState, &state_value);

        let event_head = if genesis {
            ZERO_HASH.to_string()
        } else {
            publish_gen_event(objects, &state)
        };
        let head = publish_snapshot(
            objects,
            json!({
                MODULE: {"moduleState": state, "eventHead": event_head}
            }),
        );
        (head, tree_root)
    }

    fn publish_gen_event(objects: &mut BTreeMap<String, Vec<u8>>, state: &str) -> String {
        let task_bundle = publish(objects, ObjectKind::Blob, b"task bundle\n");
        let event = json!({
            "parents": [],
            "module": MODULE,
            "ordinal": 1,
            "timestamp": TIMESTAMP,
            "engine": ENGINE,
            "stateAfter": state,
            "payload": {
                "kind": "gen",
                "fields": {
                    "mode": "full",
                    "outcome": "ok",
                    "attempts": 1,
                    "taskBundle": task_bundle,
                },
            },
        });
        publish_json(objects, ObjectKind::Event, &event)
    }

    fn publish_snapshot(objects: &mut BTreeMap<String, Vec<u8>>, root: Value) -> String {
        let value = json!({
            "parents": [ZERO_HASH],
            "seq": 1,
            "root": root,
        });
        publish_json(objects, ObjectKind::Snapshot, &value)
    }

    fn fixture(
        tag: &str,
        targets: &[(&str, bool)],
        genesis: bool,
        prompt_on_disk: &str,
        generated_on_disk: Option<&str>,
        observed: &[(&str, bool)],
    ) -> StoreFixture {
        let mut objects = BTreeMap::new();
        let (head, tree_root) = publish_head(&mut objects, targets, genesis);
        let dir = TmpDir::new(tag);
        dir.write(PROMPT_REL, prompt_on_disk);
        if let Some(body) = generated_on_disk {
            dir.write(DISK_PATH, body);
        }
        StoreFixture {
            provider: MapProvider {
                objects,
                head: Some(head),
            },
            dir,
            observed: observed
                .iter()
                .map(|(target, matches_head)| {
                    (
                        (*target).to_string(),
                        matches_head.then(|| tree_root.clone()),
                    )
                })
                .collect(),
        }
    }

    fn sc_clean(tag: &str) -> StoreFixture {
        fixture(
            tag,
            &[("rust", true)],
            false,
            PROMPT,
            Some(GENERATED_BODY),
            &[("rust", true)],
        )
    }

    fn sc_absent_module() -> StoreFixture {
        let mut objects = BTreeMap::new();
        let head = publish_snapshot(&mut objects, json!({}));
        let dir = TmpDir::new("sc-absent-module");
        dir.write(PROMPT_REL, PROMPT);
        StoreFixture {
            provider: MapProvider {
                objects,
                head: Some(head),
            },
            dir,
            observed: BTreeMap::new(),
        }
    }

    fn sc_absent_target() -> StoreFixture {
        fixture(
            "sc-absent-target",
            &[("rust", true)],
            false,
            PROMPT,
            Some(GENERATED_BODY),
            &[("rust", true), ("typescript", false)],
        )
    }

    fn sc_prompt_stale() -> StoreFixture {
        fixture(
            "sc-prompt-stale",
            &[("rust", true)],
            false,
            "The greeting module, restated.\n",
            Some(GENERATED_BODY),
            &[("rust", true)],
        )
    }

    fn sc_drift_edited() -> StoreFixture {
        drifted_fixture("sc-drift-edited", Some(EDITED_BODY), &[("rust", true)])
    }

    fn sc_drift_missing() -> StoreFixture {
        drifted_fixture("sc-drift-missing", None, &[("rust", true)])
    }

    fn sc_unattrib() -> StoreFixture {
        fixture(
            "sc-unattrib",
            &[("rust", false)],
            false,
            PROMPT,
            Some(GENERATED_BODY),
            &[("rust", true)],
        )
    }

    fn sc_current_only() -> StoreFixture {
        fixture(
            "sc-current-only",
            &[("rust", true)],
            true,
            PROMPT,
            Some(GENERATED_BODY),
            &[("rust", true)],
        )
    }

    fn sc_drift_before_unattrib() -> StoreFixture {
        drifted_fixture(
            "sc-drift-before-unattrib",
            Some(EDITED_BODY),
            &[("rust", true), ("typescript", false)],
        )
    }

    fn sc_unattrib_before_stale() -> StoreFixture {
        fixture(
            "sc-unattrib-before-stale",
            &[("rust", false)],
            false,
            PROMPT,
            Some(GENERATED_BODY),
            &[("rust", true), ("typescript", false)],
        )
    }

    fn drifted_fixture(
        tag: &str,
        generated_on_disk: Option<&str>,
        targets: &[(&str, bool)],
    ) -> StoreFixture {
        let mut built = fixture(
            tag,
            targets,
            false,
            PROMPT,
            generated_on_disk,
            &targets
                .iter()
                .map(|(name, _)| (*name, true))
                .collect::<Vec<(&str, bool)>>(),
        );
        built
            .observed
            .insert("rust".to_string(), Some(OTHER_TREE.to_string()));
        built
    }

    fn classify_head(fixture: &StoreFixture, targets: &[&str]) -> StatusEntry {
        let observe = |target: &str| -> Result<Option<String>, String> {
            Ok(fixture.observed.get(target).cloned().flatten())
        };
        let declared: Vec<String> = targets.iter().map(|name| name.to_string()).collect();
        classify_at_head(
            &fixture.provider,
            &fixture.dir.path,
            PROMPT_REL,
            MODULE,
            &declared,
            &observe,
        )
        .unwrap()
    }

    #[test]
    fn sc_clean_is_clean() {
        let entry = classify_head(&sc_clean("sc-clean"), &["rust"]);
        assert_eq!(entry.status, FileStatus::Clean);
        assert_eq!(entry.detail, "");
    }

    #[test]
    fn sc_absent_module_is_never_generated() {
        let entry = classify_head(&sc_absent_module(), &["rust"]);
        assert_eq!(entry.status, FileStatus::PromptStale);
        assert_eq!(entry.detail, "never generated");
    }

    #[test]
    fn sc_absent_target_is_not_generated() {
        let entry = classify_head(&sc_absent_target(), &["rust", "typescript"]);
        assert_eq!(entry.status, FileStatus::PromptStale);
        assert_eq!(entry.detail, "typescript: not generated");
    }

    #[test]
    fn sc_prompt_stale_is_prompt_stale() {
        let entry = classify_head(&sc_prompt_stale(), &["rust"]);
        assert_eq!(entry.status, FileStatus::PromptStale);
        assert_eq!(entry.detail, "prompt changed since gen");
    }

    #[test]
    fn sc_drift_edited_names_the_edited_workspace_path() {
        let entry = classify_head(&sc_drift_edited(), &["rust"]);
        assert_eq!(entry.status, FileStatus::Drift);
        assert_eq!(
            entry.detail,
            "rust: .napl/src/rust/greeting/src/lib.rs was edited"
        );
    }

    #[test]
    fn sc_drift_missing_names_the_missing_workspace_path() {
        let entry = classify_head(&sc_drift_missing(), &["rust"]);
        assert_eq!(entry.status, FileStatus::Drift);
        assert_eq!(
            entry.detail,
            "rust: .napl/src/rust/greeting/src/lib.rs is missing"
        );
    }

    #[test]
    fn sc_unattrib_is_unattributed() {
        let entry = classify_head(&sc_unattrib(), &["rust"]);
        assert_eq!(entry.status, FileStatus::Unattributed);
        assert_eq!(
            entry.detail,
            "generated files lack prompt attribution — run napl gen rust --force"
        );
    }

    #[test]
    fn sc_current_only_is_clean() {
        let entry = classify_head(&sc_current_only(), &["rust"]);
        assert_eq!(entry.status, FileStatus::Clean);
        assert_eq!(entry.detail, "");
    }

    #[test]
    fn sc_drift_before_unattrib_reports_the_drift() {
        let entry = classify_head(&sc_drift_before_unattrib(), &["rust", "typescript"]);
        assert_eq!(entry.status, FileStatus::Drift);
        assert_eq!(
            entry.detail,
            "rust: .napl/src/rust/greeting/src/lib.rs was edited"
        );
    }

    #[test]
    fn sc_unattrib_before_stale_reports_the_attribution() {
        let entry = classify_head(&sc_unattrib_before_stale(), &["rust", "typescript"]);
        assert_eq!(entry.status, FileStatus::Unattributed);
        assert_eq!(
            entry.detail,
            "generated files lack prompt attribution — run napl gen rust --force"
        );
    }

    #[test]
    fn the_entry_carries_the_prompt_relative_path() {
        let entry = classify_head(&sc_clean("sc-clean-file-field"), &["rust"]);
        assert_eq!(entry.file, "src/greeting.napl");
    }
}
