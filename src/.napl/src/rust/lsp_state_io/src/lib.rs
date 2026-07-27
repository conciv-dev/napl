use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use blame::{blame_file, BlameSourceEntry};
use extensions::machine_extensions;
use lsp_classify::{prepare_at_head, status_for, PromptStatus};
use lsp_context::{prompt_location_from_text, rel_to, GeneratedContext, Mechanical};
use paths_core::resolve_paths;
use reverse::{
    parse_generated_path, reverse_matches, AttributionSource, GeneratedPathInfo, ReverseMatch,
};
use schemas_attribution::{validate_attribution, Attribution};
use schemas_ir::{validate_ir, Ir};
use schemas_map::{empty_map, parse_map, prompts_for_module, NaplMap};
use schemas_ml::{validate_ml, Ml};
use snapshot_filter::{make_filter, SnapshotFilter};
use snapshot_io::observe_generated_tree;
use store_hash::{object_name, verify_object, ObjectKind};
use store_io::DiskProvider;
use store_reduce::{Classification, ObjectProvider, Observed};
use tower_lsp_server::ls_types::Location;

const FAIL_SOFT_CLASSIFICATION: Classification = Classification::Clean;

fn observation_filter() -> SnapshotFilter {
    make_filter(&[], &[], &[], &[])
}

fn yaml_to_json(raw: &str) -> Option<serde_json::Value> {
    let value: serde_yaml::Value = serde_yaml::from_str(raw).ok()?;
    serde_json::to_value(value).ok()
}

/// The nearest ancestor of `start` that directly contains a `.napl` directory.
pub fn find_workspace_root(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .skip(1)
        .find(|dir| dir.join(".napl").is_dir())
        .map(Path::to_path_buf)
}

/// The derived map cache under `root`, falling back to the empty map.
pub fn read_map(root: &Path) -> NaplMap {
    match fs::read_to_string(root.join(".napl").join("map.json")) {
        Ok(raw) => parse_map(&raw).unwrap_or_else(|_| empty_map()),
        Err(_) => empty_map(),
    }
}

/// The attribution document of `module`, or `None` when it is missing or invalid.
pub fn load_attribution(root: &Path, module: &str) -> Option<Attribution> {
    let path = root
        .join(".napl")
        .join("attribution")
        .join(format!("{module}.yaml"));
    let raw = fs::read_to_string(path).ok()?;
    validate_attribution(yaml_to_json(&raw)?).ok()
}

/// The machine-layer document of `module`, or `None` when it is missing or invalid.
pub fn load_ml(root: &Path, module: &str) -> Option<Ml> {
    for ext in machine_extensions() {
        let path = root.join(".napl").join("mapl").join(format!("{module}{ext}"));
        let Ok(raw) = fs::read_to_string(path) else {
            continue;
        };
        return validate_ml(yaml_to_json(&raw)?).ok();
    }
    None
}

/// The IR document of `module`, or `None` when it is missing or invalid.
pub fn load_ir(root: &Path, module: &str) -> Option<Ir> {
    let path = root.join(".napl").join("ir").join(format!("{module}.yaml"));
    let raw = fs::read_to_string(path).ok()?;
    validate_ir(yaml_to_json(&raw)?).ok()
}

/// Every module's attribution under `root`, tagged with its contributing prompts.
pub fn load_attribution_sources(root: &Path, map: &NaplMap) -> Vec<AttributionSource> {
    let dir = root.join(".napl").join("attribution");
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "yaml"))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();

    names
        .iter()
        .filter_map(|name| {
            let module = name.strip_suffix(".yaml").unwrap_or(name);
            let attribution = load_attribution(root, module)?;
            let prompt_files = prompts_for_module(map, &attribution.module);
            Some(AttributionSource {
                module: attribution.module,
                target: attribution.target,
                entries: attribution.entries,
                prompt_files,
            })
        })
        .collect()
}

fn blob_content<P: ObjectProvider>(provider: &P, name: Option<&str>) -> Option<String> {
    let Some(name) = name else {
        return Some(String::new());
    };
    let bytes = provider.object_bytes(name)?;
    let verified = verify_object(name, &bytes).ok()?;
    if verified.kind != ObjectKind::Blob {
        return None;
    }
    String::from_utf8(verified.payload).ok()
}

fn assemble_history<P: ObjectProvider>(
    provider: &P,
    module: &str,
    target: &str,
    tree_path: &str,
) -> Option<Vec<BlameSourceEntry>> {
    let changes = store_reduce::file_history(provider, module, target, tree_path).ok()?;
    let mut history = Vec::with_capacity(changes.len());
    for change in changes.iter().rev() {
        let old_content = blob_content(provider, change.old_hash.as_deref())?;
        let new_content = blob_content(provider, change.new_hash.as_deref())?;
        let event = store_reduce::event_by_ordinal(provider, change.seq).ok()?;
        let (timestamp, event_module) = match &event {
            Some(found) => (found.timestamp.clone(), found.module.clone()),
            None => (String::new(), String::new()),
        };
        history.push(BlameSourceEntry {
            gen: change.seq as i64,
            timestamp,
            module: event_module,
            patch: text_diff::unified_diff(&old_content, &new_content),
            prompt_diff: blame_render::render_prompt_diff(provider, change.seq).ok()?,
        });
    }
    Some(history)
}

/// The blame lines and per-generation prompt diffs of a generated file, read
/// from the content-addressed store.
pub fn load_mechanical(root: &Path, info: &GeneratedPathInfo) -> Option<Mechanical> {
    let map = read_map(root);
    let sources = load_attribution_sources(root, &map);
    let matches = reverse_matches(&sources, &info.target, &info.target_rel_path, None);
    let module = matches.first()?.module.clone();

    let provider = DiskProvider::open(&resolve_paths(root).store_root);
    let history = assemble_history(&provider, &module, &info.target, &info.target_rel_path)?;
    if history.is_empty() {
        return None;
    }

    let rel_full = format!(".napl/src/{}/{}", info.target, info.target_rel_path);
    let content = fs::read_to_string(root.join(&rel_full)).ok()?;
    let blamed = blame_file(&history, &content);
    let prompt_diff_by_gen: HashMap<i64, String> = history
        .iter()
        .map(|entry| (entry.gen, entry.prompt_diff.clone()))
        .collect();
    Some(Mechanical {
        blamed,
        prompt_diff_by_gen,
    })
}

/// The generated-file context of `doc_path`, or `None` when it is not generated.
pub fn resolve_generated_context(root: &Path, doc_path: &Path) -> Option<GeneratedContext> {
    let rel_full = rel_to(root, doc_path);
    let info = parse_generated_path(&rel_full)?;
    let map = read_map(root);
    let sources = load_attribution_sources(root, &map);
    Some(GeneratedContext {
        rel_full,
        info,
        map,
        sources,
    })
}

/// The prompt-file location the reverse match `m` points to.
pub fn prompt_location(root: &Path, m: &ReverseMatch) -> Option<Location> {
    let abs = root.join(&m.prompt_file);
    let text = fs::read_to_string(&abs).ok()?;
    prompt_location_from_text(&abs, &text, m)
}

/// The store reducer's verdict for one module and target over `observed`,
/// degrading to the fail-soft default on any reducer error.
pub fn classify_observed<P: ObjectProvider>(
    provider: &P,
    module: &str,
    target: &str,
    observed: &Observed,
) -> Classification {
    if provider.head_snapshot_hash().is_none() {
        return FAIL_SOFT_CLASSIFICATION;
    }
    store_reduce::classify(provider, module, target, observed).unwrap_or(FAIL_SOFT_CLASSIFICATION)
}

fn fail_soft_status() -> Result<PromptStatus, String> {
    Ok(status_for(FAIL_SOFT_CLASSIFICATION, false, "", None))
}

fn load_tree<P: ObjectProvider>(provider: &P, name: &str) -> Option<store_tree::Tree> {
    let bytes = provider.object_bytes(name)?;
    let verified = verify_object(name, &bytes).ok()?;
    if verified.kind != ObjectKind::Tree {
        return None;
    }
    store_tree::validate_tree(serde_json::from_slice(&verified.payload).ok()?).ok()
}

fn head_tree_files<P: ObjectProvider>(
    provider: &P,
    tree: &store_tree::Tree,
    prefix: &str,
    files: &mut Vec<(String, String)>,
) -> Option<()> {
    for entry in &tree.entries {
        let path = if prefix.is_empty() {
            entry.name.clone()
        } else {
            format!("{prefix}/{}", entry.name)
        };
        match entry.kind {
            store_tree::EntryKind::Dir => {
                let subtree = load_tree(provider, &entry.hash)?;
                head_tree_files(provider, &subtree, &path, files)?;
            }
            store_tree::EntryKind::File => files.push((path, entry.hash.clone())),
        }
    }
    Some(())
}

fn sample_drift<P: ObjectProvider>(
    provider: &P,
    root: &Path,
    module: &str,
    target: &str,
) -> Option<Option<String>> {
    let mut files = Vec::new();
    if let Some(tree) = store_reduce::tree_at(provider, module, target).ok()? {
        head_tree_files(provider, &tree, "", &mut files)?;
    }

    for (tree_path, _) in &files {
        let rel_full = format!(".napl/src/{target}/{tree_path}");
        if !root.join(&rel_full).exists() {
            return Some(Some(rel_full));
        }
    }

    for (tree_path, recorded) in &files {
        let rel_full = format!(".napl/src/{target}/{tree_path}");
        let bytes = fs::read(root.join(&rel_full)).ok()?;
        if object_name(ObjectKind::Blob, &bytes) != *recorded {
            return Some(Some(rel_full));
        }
    }

    Some(None)
}

fn winning_verdict<'a>(verdicts: &[(&'a str, Classification)]) -> (&'a str, Classification) {
    for (target, classification) in verdicts {
        if *classification == Classification::Drifted {
            return (target, *classification);
        }
    }
    for (target, classification) in verdicts {
        if *classification == Classification::Unattributed {
            return (target, *classification);
        }
    }
    for (target, classification) in verdicts {
        if matches!(
            classification,
            Classification::NeverGenerated | Classification::PromptStale
        ) {
            return (target, *classification);
        }
    }
    let first = verdicts.first().map(|(target, _)| *target).unwrap_or("");
    (first, FAIL_SOFT_CLASSIFICATION)
}

/// The status of the prompt at `rel_path`, classified against the store's HEAD.
pub fn classify_prompt(
    root: &Path,
    rel_path: &str,
    raw: &str,
    map: &NaplMap,
) -> Result<PromptStatus, String> {
    let prepared = prepare_at_head(rel_path, raw, map)?;
    let module = prepared.module();
    let provider = DiskProvider::open(&resolve_paths(root).store_root);

    let Ok(head_prompt) = store_reduce::prompt_bytes_at_head(&provider, module) else {
        return fail_soft_status();
    };
    let module_present = head_prompt.is_some();

    let prompt_blob = if root.join(rel_path).exists() {
        Some(object_name(ObjectKind::Blob, raw.as_bytes()))
    } else {
        None
    };

    let mut verdicts: Vec<(&str, Classification)> = Vec::with_capacity(prepared.targets().len());
    for target in prepared.targets() {
        let filter = observation_filter();
        let target_dir = root.join(".napl").join("src").join(target);
        let Ok(generated_tree) = observe_generated_tree(&target_dir, &filter) else {
            return fail_soft_status();
        };
        let observed = Observed {
            prompt_blob: prompt_blob.clone(),
            generated_tree,
        };
        verdicts.push((
            target.as_str(),
            classify_observed(&provider, module, target, &observed),
        ));
    }

    let (target, classification) = winning_verdict(&verdicts);
    let drift_file = if classification == Classification::Drifted {
        match sample_drift(&provider, root, module, target) {
            Some(sampled) => sampled,
            None => return fail_soft_status(),
        }
    } else {
        None
    };

    Ok(status_for(
        classification,
        module_present,
        target,
        drift_file.as_deref(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::collections::BTreeMap;
    use store_objects::{
        Event, EventPayload, GenFields, GenMode, GenOutcome, ModuleState, RootEntry, Snapshot,
        StateRef, TargetArtifacts,
    };
    use tempfile::TempDir;

    fn write(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn workspace() -> TempDir {
        let dir = TempDir::new().unwrap();
        fs::create_dir_all(dir.path().join(".napl")).unwrap();
        dir
    }

    const PROMPT_REL: &str = "prompts/greeting.napl";
    const PROMPT_RAW: &str = "---\nmodule: greeting\ntargets: [rust]\n---\nSay hello.\n";
    const GENERATED_REL: &str = ".napl/src/rust/greeting.rs";
    const MODULE: &str = "greeting";
    const TARGET: &str = "rust";
    const CORPUS_PROMPT: &str = "The greeting module.\n";
    const DISK_PROMPT: &str = "---\nmodule: greeting\ntargets: [rust]\n---\nThe greeting module.\n";
    const ABSENT_MODULE_PROMPT: &str = "---\nmodule: farewell\ntargets: [rust]\n---\nBye.\n";
    const CORPUS_FILE: &str = "greeting.rs";
    const CORPUS_BODY: &str = "pub fn greeting() {}\n";
    const TIMESTAMP: &str = "2026-07-26T00:00:00Z";
    const ENGINE: &str = "napl-test";
    const GENESIS: &str = "0000000000000000000000000000000000000000000000000000000000000000";
    const OTHER_PROMPT_HASH: &str =
        "1111111111111111111111111111111111111111111111111111111111111111";
    const OTHER_TREE_HASH: &str =
        "2222222222222222222222222222222222222222222222222222222222222222";
    const ABSENT_MODULE: &str = "farewell";

    fn map_with_record(files: &[&str]) -> NaplMap {
        let mut map = empty_map();
        let mut record = schemas_map::PromptRecord {
            module: MODULE.to_string(),
            prompt_hash: "h".to_string(),
            declared_targets: vec![TARGET.to_string()],
            targets: Default::default(),
        };
        record.targets.insert(
            TARGET.to_string(),
            schemas_map::PromptTargetRecord {
                prompt_hash_at_gen: Some("h".to_string()),
                files: files.iter().map(|f| f.to_string()).collect(),
                unattributed: None,
            },
        );
        map.prompts.insert(PROMPT_REL.to_string(), record);
        map
    }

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

    impl MapProvider {
        fn fingerprint(&self) -> (BTreeMap<String, Vec<u8>>, Option<String>) {
            (self.objects.clone(), self.head.clone())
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
            let name = object_name(kind, &payload);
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

        fn provider(self, head: Option<String>) -> MapProvider {
            MapProvider {
                objects: self.objects,
                head,
            }
        }
    }

    struct Side {
        prompt_blob: String,
        generated_tree: String,
        state: String,
    }

    fn attribution_value() -> Value {
        json!({
            "module": MODULE,
            "target": TARGET,
            "entries": [
                {
                    "promptLines": [1, 1],
                    "file": CORPUS_FILE,
                    "lines": [1, 1],
                    "note": "the greeting function",
                }
            ],
        })
    }

    fn build_side(builder: &mut Builder, prompt: &str, target: &str, body: &str, mode: u32) -> Side {
        let prompt_blob = builder.publish_blob(prompt.as_bytes());
        let index = store_blocks::segment(prompt, store_blocks::SEG_VERSION);
        let block_index = builder.publish_json(
            ObjectKind::BlockIndex,
            &serde_json::to_value(&index).unwrap(),
        );

        let file_blob = builder.publish_blob(body.as_bytes());
        let built = store_tree::build_tree(&[store_tree::TreeFile {
            path: CORPUS_FILE.to_string(),
            hash: file_blob,
            mode,
        }])
        .unwrap();
        for tree in built.objects.values() {
            builder.publish_json(ObjectKind::Tree, &serde_json::to_value(tree).unwrap());
        }

        let attribution = builder.publish(
            ObjectKind::Blob,
            store_hash::canonical_json(&attribution_value()),
        );

        let state_value = serde_json::to_value(ModuleState {
            prompt_blob: prompt_blob.clone(),
            block_index,
            mapl: None,
            ir: None,
            targets: BTreeMap::from([(
                target.to_string(),
                TargetArtifacts {
                    generated_tree: built.root.clone(),
                    attribution: Some(attribution),
                },
            )]),
        })
        .unwrap();
        let state = builder.publish_json(ObjectKind::ModuleState, &state_value);

        Side {
            prompt_blob,
            generated_tree: built.root,
            state,
        }
    }

    fn gen_event(builder: &mut Builder, state: &str) -> String {
        let task_bundle = builder.publish_blob(b"task bundle\n");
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
        builder.publish_json(ObjectKind::Event, &serde_json::to_value(&event).unwrap())
    }

    fn snapshot(builder: &mut Builder, state: &str, event_head: &str) -> String {
        let value = serde_json::to_value(Snapshot {
            parents: vec![GENESIS.to_string()],
            seq: 1,
            root: BTreeMap::from([(
                MODULE.to_string(),
                RootEntry {
                    module_state: state.to_string(),
                    event_head: event_head.to_string(),
                },
            )]),
        })
        .unwrap();
        builder.publish_json(ObjectKind::Snapshot, &value)
    }

    struct Fixture {
        provider: MapProvider,
        side: Side,
    }

    fn clean_parts(prompt: &str, target: &str, body: &str, mode: u32) -> (Builder, Side, String) {
        let mut builder = builder();
        let side = build_side(&mut builder, prompt, target, body, mode);
        let event_head = gen_event(&mut builder, &side.state);
        let head = snapshot(&mut builder, &side.state, &event_head);
        (builder, side, head)
    }

    fn clean_fixture(prompt: &str) -> Fixture {
        let (builder, side, head) = clean_parts(prompt, TARGET, CORPUS_BODY, store_tree::FILE_MODE);
        Fixture {
            provider: builder.provider(Some(head)),
            side,
        }
    }

    fn lsp_clean() -> Fixture {
        clean_fixture(CORPUS_PROMPT)
    }

    fn lsp_current_only() -> Fixture {
        let mut builder = builder();
        let side = build_side(
            &mut builder,
            CORPUS_PROMPT,
            TARGET,
            CORPUS_BODY,
            store_tree::FILE_MODE,
        );
        let head = snapshot(&mut builder, &side.state, GENESIS);
        Fixture {
            provider: builder.provider(Some(head)),
            side,
        }
    }

    fn without_state(fixture: Fixture) -> Fixture {
        let mut objects = fixture.provider.objects;
        objects.remove(&fixture.side.state);
        Fixture {
            provider: MapProvider {
                objects,
                head: fixture.provider.head,
            },
            side: fixture.side,
        }
    }

    fn lsp_missing_state() -> Fixture {
        without_state(lsp_clean())
    }

    fn with_corrupt_head(fixture: Fixture) -> Fixture {
        let mut objects = fixture.provider.objects;
        let head = fixture.provider.head.clone().unwrap();
        objects.insert(
            head,
            store_hash::envelope_bytes(ObjectKind::Snapshot, b"not the snapshot\n"),
        );
        Fixture {
            provider: MapProvider {
                objects,
                head: fixture.provider.head,
            },
            side: fixture.side,
        }
    }

    fn lsp_corrupt_head() -> Fixture {
        with_corrupt_head(lsp_clean())
    }

    fn lsp_no_head() -> Fixture {
        let (builder, side, _head) =
            clean_parts(CORPUS_PROMPT, TARGET, CORPUS_BODY, store_tree::FILE_MODE);
        Fixture {
            provider: builder.provider(None),
            side,
        }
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

    fn install_store(store_root: &Path, provider: &MapProvider) {
        for (name, bytes) in &provider.objects {
            let path = store_root.join("objects").join(&name[..2]).join(&name[2..]);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        if let Some(head) = &provider.head {
            fs::create_dir_all(store_root).unwrap();
            fs::write(store_root.join("HEAD"), format!("{head}\n")).unwrap();
        }
    }

    fn store_root_of(root: &Path) -> PathBuf {
        resolve_paths(root).store_root
    }

    fn store_fingerprint(root: &Path) -> Vec<(String, Vec<u8>)> {
        let mut found = Vec::new();
        let store_root = store_root_of(root);
        let mut stack = vec![store_root.clone()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    found.push((
                        rel_to(&store_root, &path),
                        fs::read(&path).unwrap_or_default(),
                    ));
                }
            }
        }
        found.sort();
        found
    }

    #[test]
    fn find_workspace_root_walks_up_to_the_napl_directory() {
        let dir = workspace();
        let nested = dir.path().join("a").join("b");
        fs::create_dir_all(&nested).unwrap();
        let found = find_workspace_root(&nested.join("file.napl")).unwrap();
        assert_eq!(
            fs::canonicalize(found).unwrap(),
            fs::canonicalize(dir.path()).unwrap()
        );
    }

    #[test]
    fn find_workspace_root_ignores_the_start_path_itself() {
        let dir = workspace();
        assert_eq!(find_workspace_root(dir.path()), None);
    }

    #[test]
    fn find_workspace_root_reports_nothing_without_a_state_tree() {
        let dir = TempDir::new().unwrap();
        let nested = dir.path().join("a");
        fs::create_dir_all(&nested).unwrap();
        assert_eq!(find_workspace_root(&nested), None);
    }

    #[test]
    fn read_map_parses_the_map_file() {
        let dir = workspace();
        let map = map_with_record(&[GENERATED_REL]);
        write(dir.path(), ".napl/map.json", &schemas_map::map_to_json(&map));
        assert!(read_map(dir.path()).prompts.contains_key(PROMPT_REL));
    }

    #[test]
    fn read_map_falls_back_to_the_empty_map_when_the_file_is_corrupt() {
        let dir = workspace();
        write(dir.path(), ".napl/map.json", "not json at all");
        assert_eq!(read_map(dir.path()), empty_map());
    }

    #[test]
    fn read_map_falls_back_to_the_empty_map_when_the_file_is_missing() {
        let dir = workspace();
        assert_eq!(read_map(dir.path()), empty_map());
    }

    #[test]
    fn load_attribution_reads_a_valid_document() {
        let dir = workspace();
        write(
            dir.path(),
            ".napl/attribution/greeting.yaml",
            "module: greeting\ntarget: rust\nentries:\n  - promptLines: [1, 2]\n    file: greeting.rs\n    lines: [1, 3]\n    note: hello\n",
        );
        let attribution = load_attribution(dir.path(), "greeting").unwrap();
        assert_eq!(attribution.module, "greeting");
        assert_eq!(attribution.entries.len(), 1);
    }

    #[test]
    fn load_attribution_reports_nothing_for_a_missing_file() {
        let dir = workspace();
        assert!(load_attribution(dir.path(), "greeting").is_none());
    }

    #[test]
    fn load_attribution_reports_nothing_for_malformed_yaml() {
        let dir = workspace();
        write(
            dir.path(),
            ".napl/attribution/greeting.yaml",
            "module: [unclosed\n",
        );
        assert!(load_attribution(dir.path(), "greeting").is_none());
    }

    #[test]
    fn load_attribution_reports_nothing_when_validation_fails() {
        let dir = workspace();
        write(
            dir.path(),
            ".napl/attribution/greeting.yaml",
            "module: greeting\n",
        );
        assert!(load_attribution(dir.path(), "greeting").is_none());
    }

    #[test]
    fn load_ml_tries_the_machine_extensions_in_order() {
        let dir = workspace();
        let ext = machine_extensions()[1];
        write(
            dir.path(),
            &format!(".napl/mapl/greeting{ext}"),
            "module: greeting\ntarget: rust\nentries:\n  - promptLines: [1, 1]\n    kind: assumption\n    message: careful\n    reasoning: because\n",
        );
        let ml = load_ml(dir.path(), "greeting").unwrap();
        assert_eq!(ml.entries.len(), 1);
    }

    #[test]
    fn load_ml_commits_to_the_first_readable_extension() {
        let dir = workspace();
        let first = machine_extensions()[0];
        let second = machine_extensions()[1];
        write(
            dir.path(),
            &format!(".napl/mapl/greeting{first}"),
            "module: greeting\n",
        );
        write(
            dir.path(),
            &format!(".napl/mapl/greeting{second}"),
            "module: greeting\ntarget: rust\nentries: []\n",
        );
        assert!(load_ml(dir.path(), "greeting").is_none());
    }

    #[test]
    fn load_ml_reports_nothing_without_any_document() {
        let dir = workspace();
        assert!(load_ml(dir.path(), "greeting").is_none());
    }

    #[test]
    fn load_ir_reads_a_valid_document() {
        let dir = workspace();
        write(
            dir.path(),
            ".napl/ir/greeting.yaml",
            "module: greeting\ndeps: []\ntypes: []\nfunctions: []\ntests: []\n",
        );
        assert_eq!(load_ir(dir.path(), "greeting").unwrap().module, "greeting");
    }

    #[test]
    fn load_ir_reports_nothing_for_a_missing_file() {
        let dir = workspace();
        assert!(load_ir(dir.path(), "greeting").is_none());
    }

    #[test]
    fn load_attribution_sources_aggregates_yaml_documents_in_sorted_order() {
        let dir = workspace();
        for module in ["zulu", "alpha"] {
            write(
                dir.path(),
                &format!(".napl/attribution/{module}.yaml"),
                &format!("module: {module}\ntarget: rust\nentries: []\n"),
            );
        }
        write(dir.path(), ".napl/attribution/notes.txt", "ignored");
        let sources = load_attribution_sources(dir.path(), &empty_map());
        let modules: Vec<&str> = sources.iter().map(|s| s.module.as_str()).collect();
        assert_eq!(modules, vec!["alpha", "zulu"]);
    }

    #[test]
    fn load_attribution_sources_tags_each_module_with_its_prompt_files() {
        let dir = workspace();
        write(
            dir.path(),
            ".napl/attribution/greeting.yaml",
            "module: greeting\ntarget: rust\nentries: []\n",
        );
        let map = map_with_record(&[GENERATED_REL]);
        let sources = load_attribution_sources(dir.path(), &map);
        assert_eq!(sources[0].prompt_files, vec![PROMPT_REL.to_string()]);
    }

    #[test]
    fn load_attribution_sources_strips_only_one_yaml_suffix() {
        let dir = workspace();
        write(
            dir.path(),
            ".napl/attribution/greeting.yaml.yaml",
            "module: greeting.yaml\ntarget: rust\nentries: []\n",
        );
        let sources = load_attribution_sources(dir.path(), &empty_map());
        let modules: Vec<&str> = sources.iter().map(|s| s.module.as_str()).collect();
        assert_eq!(modules, vec!["greeting.yaml"]);
    }

    #[test]
    fn load_attribution_sources_skips_documents_that_do_not_load() {
        let dir = workspace();
        write(
            dir.path(),
            ".napl/attribution/broken.yaml",
            "module: greeting\n",
        );
        assert!(load_attribution_sources(dir.path(), &empty_map()).is_empty());
    }

    #[test]
    fn load_attribution_sources_is_empty_without_the_directory() {
        let dir = workspace();
        assert!(load_attribution_sources(dir.path(), &empty_map()).is_empty());
    }

    fn info() -> GeneratedPathInfo {
        GeneratedPathInfo {
            target: TARGET.to_string(),
            target_rel_path: CORPUS_FILE.to_string(),
        }
    }

    fn seed_owned_workspace(dir: &TempDir) -> Fixture {
        write(
            dir.path(),
            ".napl/map.json",
            &schemas_map::map_to_json(&map_with_record(&[GENERATED_REL])),
        );
        write(
            dir.path(),
            ".napl/attribution/greeting.yaml",
            &format!("module: {MODULE}\ntarget: {TARGET}\nentries:\n  - promptLines: [1, 1]\n    file: {CORPUS_FILE}\n    lines: [1, 1]\n    note: hello\n"),
        );
        let fixture = lsp_clean();
        install_store(&store_root_of(dir.path()), &fixture.provider);
        fixture
    }

    #[test]
    fn load_mechanical_reconstructs_the_history_from_the_stored_blobs_and_events() {
        let dir = workspace();
        let fixture = seed_owned_workspace(&dir);
        let history =
            assemble_history(&fixture.provider, MODULE, TARGET, CORPUS_FILE).expect("a history");
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].gen, 1);
        assert_eq!(history[0].timestamp, TIMESTAMP);
        assert_eq!(history[0].module, MODULE);
        assert_eq!(history[0].patch, text_diff::unified_diff("", CORPUS_BODY));
        assert_eq!(
            history[0].prompt_diff,
            blame_render::render_prompt_diff(&fixture.provider, 1).unwrap()
        );
    }

    #[test]
    fn load_mechanical_blames_the_generated_file_from_the_store() {
        let dir = workspace();
        let fixture = seed_owned_workspace(&dir);
        write(dir.path(), GENERATED_REL, CORPUS_BODY);
        let mechanical = load_mechanical(dir.path(), &info()).unwrap();
        assert_eq!(mechanical.blamed.len(), 1);
        assert_eq!(mechanical.blamed[0].gen, 1);
        assert_eq!(
            mechanical.prompt_diff_by_gen.get(&1).map(String::as_str),
            Some(
                blame_render::render_prompt_diff(&fixture.provider, 1)
                    .unwrap()
                    .as_str()
            )
        );
    }

    #[test]
    fn load_mechanical_reports_nothing_without_an_owning_source() {
        let dir = workspace();
        let fixture = lsp_clean();
        install_store(&store_root_of(dir.path()), &fixture.provider);
        write(dir.path(), GENERATED_REL, CORPUS_BODY);
        assert!(load_mechanical(dir.path(), &info()).is_none());
    }

    #[test]
    fn load_mechanical_reports_nothing_without_a_store() {
        let dir = workspace();
        write(
            dir.path(),
            ".napl/attribution/greeting.yaml",
            &format!("module: {MODULE}\ntarget: {TARGET}\nentries: []\n"),
        );
        write(dir.path(), GENERATED_REL, CORPUS_BODY);
        assert!(load_mechanical(dir.path(), &info()).is_none());
    }

    #[test]
    fn load_mechanical_reports_nothing_over_a_current_state_only_module() {
        let dir = workspace();
        write(
            dir.path(),
            ".napl/attribution/greeting.yaml",
            &format!("module: {MODULE}\ntarget: {TARGET}\nentries: []\n"),
        );
        let fixture = lsp_current_only();
        install_store(&store_root_of(dir.path()), &fixture.provider);
        write(dir.path(), GENERATED_REL, CORPUS_BODY);
        assert!(load_mechanical(dir.path(), &info()).is_none());
    }

    #[test]
    fn load_mechanical_reports_nothing_when_the_generated_file_is_gone() {
        let dir = workspace();
        seed_owned_workspace(&dir);
        assert!(load_mechanical(dir.path(), &info()).is_none());
    }

    #[test]
    fn resolve_generated_context_describes_a_generated_file() {
        let dir = workspace();
        let map = map_with_record(&[GENERATED_REL]);
        write(dir.path(), ".napl/map.json", &schemas_map::map_to_json(&map));
        write(
            dir.path(),
            ".napl/attribution/greeting.yaml",
            "module: greeting\ntarget: rust\nentries: []\n",
        );
        let ctx = resolve_generated_context(dir.path(), &dir.path().join(GENERATED_REL)).unwrap();
        assert_eq!(ctx.rel_full, GENERATED_REL);
        assert_eq!(ctx.info.target, "rust");
        assert_eq!(ctx.info.target_rel_path, "greeting.rs");
        assert_eq!(ctx.sources.len(), 1);
        assert!(ctx.map.prompts.contains_key(PROMPT_REL));
    }

    #[test]
    fn resolve_generated_context_rejects_a_path_outside_the_generated_tree() {
        let dir = workspace();
        assert!(resolve_generated_context(dir.path(), &dir.path().join("src/lib.rs")).is_none());
    }

    #[test]
    fn prompt_location_resolves_the_matched_prompt_span() {
        let dir = workspace();
        write(dir.path(), PROMPT_REL, PROMPT_RAW);
        let m = ReverseMatch {
            module: "greeting".to_string(),
            target: "rust".to_string(),
            prompt_file: PROMPT_REL.to_string(),
            note: String::new(),
            prompt_lines: schemas_line_range::LineRange::new(1, 1),
            code_lines: schemas_line_range::LineRange::new(1, 1),
        };
        let loc = prompt_location(dir.path(), &m).unwrap();
        assert_eq!(loc.range.start.line, 4);
        assert!(loc.uri.as_str().ends_with("greeting.napl"));
    }

    #[test]
    fn prompt_location_reports_nothing_for_a_missing_prompt_file() {
        let dir = workspace();
        let m = ReverseMatch {
            module: "greeting".to_string(),
            target: "rust".to_string(),
            prompt_file: PROMPT_REL.to_string(),
            note: String::new(),
            prompt_lines: schemas_line_range::LineRange::new(1, 1),
            code_lines: schemas_line_range::LineRange::new(1, 1),
        };
        assert!(prompt_location(dir.path(), &m).is_none());
    }

    #[test]
    fn classify_observed_reports_clean_over_the_matching_observation() {
        let fixture = lsp_clean();
        let before = fixture.provider.fingerprint();
        let observed = matching(&fixture.side);
        assert_eq!(
            classify_observed(&fixture.provider, MODULE, TARGET, &observed),
            Classification::Clean
        );
        assert_eq!(fixture.provider.fingerprint(), before);
    }

    #[test]
    fn classify_observed_reports_never_generated_for_a_module_absent_from_head() {
        let fixture = lsp_clean();
        let before = fixture.provider.fingerprint();
        let observed = matching(&fixture.side);
        assert_eq!(
            classify_observed(&fixture.provider, ABSENT_MODULE, TARGET, &observed),
            Classification::NeverGenerated
        );
        assert_eq!(fixture.provider.fingerprint(), before);
    }

    #[test]
    fn classify_observed_reports_prompt_stale_over_the_prompt_mismatch_observation() {
        let fixture = lsp_clean();
        let before = fixture.provider.fingerprint();
        let observed = prompt_mismatch(&fixture.side);
        assert_eq!(
            classify_observed(&fixture.provider, MODULE, TARGET, &observed),
            Classification::PromptStale
        );
        assert_eq!(fixture.provider.fingerprint(), before);
    }

    #[test]
    fn classify_observed_reports_drifted_over_the_tree_mismatch_observation() {
        let fixture = lsp_clean();
        let before = fixture.provider.fingerprint();
        let observed = tree_mismatch(&fixture.side);
        assert_eq!(
            classify_observed(&fixture.provider, MODULE, TARGET, &observed),
            Classification::Drifted
        );
        assert_eq!(fixture.provider.fingerprint(), before);
    }

    #[test]
    fn classify_observed_reports_current_state_only_over_the_genesis_event_head() {
        let fixture = lsp_current_only();
        let before = fixture.provider.fingerprint();
        let observed = matching(&fixture.side);
        assert_eq!(
            classify_observed(&fixture.provider, MODULE, TARGET, &observed),
            Classification::CurrentStateOnly
        );
        assert_eq!(fixture.provider.fingerprint(), before);
    }

    #[test]
    fn classify_observed_degrades_when_the_module_state_object_is_missing() {
        let fixture = lsp_missing_state();
        let before = fixture.provider.fingerprint();
        let observed = matching(&fixture.side);
        assert_eq!(
            classify_observed(&fixture.provider, MODULE, TARGET, &observed),
            FAIL_SOFT_CLASSIFICATION
        );
        assert_eq!(fixture.provider.fingerprint(), before);
    }

    #[test]
    fn classify_observed_degrades_when_the_head_object_is_corrupt() {
        let fixture = lsp_corrupt_head();
        let before = fixture.provider.fingerprint();
        let observed = matching(&fixture.side);
        assert_eq!(
            classify_observed(&fixture.provider, MODULE, TARGET, &observed),
            FAIL_SOFT_CLASSIFICATION
        );
        assert_eq!(fixture.provider.fingerprint(), before);
    }

    #[test]
    fn classify_observed_degrades_when_the_store_has_no_head() {
        let fixture = lsp_no_head();
        let before = fixture.provider.fingerprint();
        let observed = matching(&fixture.side);
        assert_eq!(
            classify_observed(&fixture.provider, MODULE, TARGET, &observed),
            FAIL_SOFT_CLASSIFICATION
        );
        assert_eq!(fixture.provider.fingerprint(), before);
    }

    fn store_prompt(dir: &TempDir) {
        write(dir.path(), PROMPT_REL, DISK_PROMPT);
    }

    fn classify(dir: &TempDir) -> Result<PromptStatus, String> {
        classify_prompt(dir.path(), PROMPT_REL, DISK_PROMPT, &empty_map())
    }

    #[test]
    fn classify_prompt_reports_never_generated_for_a_module_absent_from_head() {
        let dir = workspace();
        write(dir.path(), PROMPT_REL, ABSENT_MODULE_PROMPT);
        write(dir.path(), GENERATED_REL, CORPUS_BODY);
        install_store(
            &store_root_of(dir.path()),
            &clean_fixture(DISK_PROMPT).provider,
        );
        let status =
            classify_prompt(dir.path(), PROMPT_REL, ABSENT_MODULE_PROMPT, &empty_map()).unwrap();
        assert_eq!(
            status,
            PromptStatus::PromptStale {
                detail: "never generated".to_string()
            }
        );
    }

    #[test]
    fn classify_prompt_reports_the_target_as_not_generated_for_a_present_module() {
        let dir = workspace();
        store_prompt(&dir);
        let (builder, _side, head) =
            clean_parts(DISK_PROMPT, "ts", CORPUS_BODY, store_tree::FILE_MODE);
        install_store(&store_root_of(dir.path()), &builder.provider(Some(head)));
        assert_eq!(
            classify(&dir).unwrap(),
            PromptStatus::PromptStale {
                detail: format!("{TARGET}: not generated")
            }
        );
    }

    #[test]
    fn classify_prompt_names_the_drifted_file_at_its_workspace_relative_path() {
        let dir = workspace();
        store_prompt(&dir);
        let fixture = clean_fixture(DISK_PROMPT);
        install_store(&store_root_of(dir.path()), &fixture.provider);
        write(dir.path(), GENERATED_REL, "edited by hand\n");
        assert_eq!(
            classify(&dir).unwrap(),
            PromptStatus::Drift {
                target: TARGET.to_string(),
                file: GENERATED_REL.to_string(),
            }
        );
    }

    #[test]
    fn classify_prompt_reports_clean_when_the_working_tree_matches_head() {
        let dir = workspace();
        store_prompt(&dir);
        let fixture = clean_fixture(DISK_PROMPT);
        install_store(&store_root_of(dir.path()), &fixture.provider);
        write(dir.path(), GENERATED_REL, CORPUS_BODY);
        assert_eq!(classify(&dir).unwrap(), PromptStatus::Clean);
    }

    #[test]
    fn classify_prompt_degrades_when_the_store_object_is_missing() {
        let dir = workspace();
        store_prompt(&dir);
        let fixture = without_state(clean_fixture(DISK_PROMPT));
        install_store(&store_root_of(dir.path()), &fixture.provider);
        write(dir.path(), GENERATED_REL, CORPUS_BODY);
        let before = store_fingerprint(dir.path());
        assert_eq!(classify(&dir), Ok(PromptStatus::Clean));
        assert_eq!(store_fingerprint(dir.path()), before);
    }

    #[test]
    fn classify_prompt_degrades_when_the_head_object_is_corrupt() {
        let dir = workspace();
        store_prompt(&dir);
        let fixture = with_corrupt_head(clean_fixture(DISK_PROMPT));
        install_store(&store_root_of(dir.path()), &fixture.provider);
        write(dir.path(), GENERATED_REL, CORPUS_BODY);
        let before = store_fingerprint(dir.path());
        assert_eq!(classify(&dir), Ok(PromptStatus::Clean));
        assert_eq!(store_fingerprint(dir.path()), before);
    }

    #[test]
    fn classify_prompt_observes_the_generated_directory_through_the_committed_observer() {
        let dir = workspace();
        store_prompt(&dir);
        let fixture = clean_fixture(DISK_PROMPT);
        install_store(&store_root_of(dir.path()), &fixture.provider);
        write(dir.path(), GENERATED_REL, CORPUS_BODY);
        let filter = observation_filter();
        let observed =
            observe_generated_tree(&dir.path().join(".napl").join("src").join(TARGET), &filter)
                .unwrap();
        assert_eq!(observed, Some(fixture.side.generated_tree.clone()));
        assert_eq!(classify(&dir).unwrap(), PromptStatus::Clean);
    }

    #[cfg(unix)]
    #[test]
    fn classify_prompt_degrades_when_the_observer_cannot_read_the_generated_tree() {
        use std::os::unix::fs::PermissionsExt;

        let dir = workspace();
        store_prompt(&dir);
        let fixture = clean_fixture(DISK_PROMPT);
        install_store(&store_root_of(dir.path()), &fixture.provider);
        write(dir.path(), GENERATED_REL, CORPUS_BODY);
        let generated = dir.path().join(GENERATED_REL);
        fs::set_permissions(&generated, fs::Permissions::from_mode(0o000)).unwrap();
        let status = classify(&dir);
        fs::set_permissions(&generated, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(status, Ok(PromptStatus::Clean));
    }

    #[cfg(unix)]
    #[test]
    fn classify_prompt_inherits_the_executable_bit_policy_of_the_committed_observer() {
        use std::os::unix::fs::PermissionsExt;

        let dir = workspace();
        store_prompt(&dir);
        let (builder, side, head) =
            clean_parts(DISK_PROMPT, TARGET, CORPUS_BODY, store_tree::EXEC_MODE);
        install_store(&store_root_of(dir.path()), &builder.provider(Some(head)));
        write(dir.path(), GENERATED_REL, CORPUS_BODY);
        let generated = dir.path().join(GENERATED_REL);
        fs::set_permissions(&generated, fs::Permissions::from_mode(0o755)).unwrap();

        let filter = observation_filter();
        let observed =
            observe_generated_tree(&dir.path().join(".napl").join("src").join(TARGET), &filter)
                .unwrap();
        assert_eq!(observed, Some(side.generated_tree.clone()));
        assert_eq!(classify(&dir).unwrap(), PromptStatus::Clean);
    }

    #[test]
    fn classify_prompt_passes_the_prompt_resolution_error_through() {
        let dir = workspace();
        let err = classify_prompt(dir.path(), PROMPT_REL, "no frontmatter", &empty_map())
            .unwrap_err();
        assert_eq!(
            err,
            "missing YAML frontmatter: a prompt file must start with a --- delimited block"
        );
    }
}
