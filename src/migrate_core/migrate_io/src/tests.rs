use std::collections::BTreeMap;

use super::*;

const A64: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B64: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const F64: &str = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
const H2_64: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const ZERO64: &str = "0000000000000000000000000000000000000000000000000000000000000000";

const NAME_SNAP: &str = "8157965a4ea89aff71b226fffc08298376f1cbe6e2b113b7d3b34c5ff7a0e845";
const NAME_SNAP_PATH: &str =
    "objects/81/57965a4ea89aff71b226fffc08298376f1cbe6e2b113b7d3b34c5ff7a0e845";
const NAME_BLOB: &str = "ed2f545b2702bcc01d9d013e8c0719e330c176c7729b6fe6b73c0f4310a35360";
const NAME_BLOB_PATH: &str =
    "objects/ed/2f545b2702bcc01d9d013e8c0719e330c176c7729b6fe6b73c0f4310a35360";

const MAP_VIEW: &str = r#"{
  "version": 2,
  "prompts": {
    "prompts/greeting.md": {
      "module": "greeting",
      "promptHash": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
      "declaredTargets": ["rust"],
      "targets": {
        "rust": {
          "promptHashAtGen": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
          "files": [".napl/src/rust/greeting.rs"]
        }
      }
    }
  },
  "files": {
    "a.rs": {
      "target": "rust",
      "hash": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
      "prompts": ["prompts/greeting.md"]
    },
    ".napl/src/rust/greeting.rs": {
      "target": "rust",
      "hash": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
      "prompts": ["prompts/greeting.md"]
    }
  }
}"#;

const MAP_BAD: &str = r#"{"version":2}"#;

const PROMPT_GREETING: &[u8] = b"# Greeting\n\nSay hello to the world.\n";
const MAPL_GREETING: &[u8] = b"module: greeting\n";
const ATTRIBUTION_GREETING: &[u8] = b"module: greeting\ntarget: rust\nentries: []\n";
const GENERATED_GREETING: &[u8] = b"pub fn greet() -> &'static str { \"hi\" }\n";

const PROMPT_BLOB_NAME: &str = "45b2871a9dd98a8c943d93e345cba9f284f39aec307f3d9c9530561f3ce2382f";
const MAPL_BLOB_NAME: &str = "4b693e63b8c3b60e9c15db024bf8591e2ebb2af1da3dbe480c1c1a94ec7288ca";
const GENERATED_BLOB_NAME: &str =
    "e642c6c1db8a3afbd4f38967c99aa12fb18839e27fb65db9a3adfaec1d703698";

fn attribution_document() -> store_diff::Attribution {
    store_diff::Attribution {
        module: "greeting".to_string(),
        target: "rust".to_string(),
        entries: Vec::new(),
    }
}

fn canonical_attribution_greeting() -> Vec<u8> {
    let value =
        serde_json::to_value(attribution_document()).expect("the ownership document serializes");
    store_hash::canonical_json(&value)
}

fn write_at(root: &std::path::Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("the fixture directory is creatable");
    }
    std::fs::write(path, bytes).expect("the fixture file is writable");
}

fn root_clean(root: &std::path::Path) {
    write_at(
        root,
        "journal.jsonl",
        concat!(
            "{\"gen\":1,\"module\":\"m\",\"target\":\"rust\",\"files\":[{\"path\":\"a.rs\",\"hashBefore\":null,\"hashAfter\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"}]}\n",
            "{\"gen\":2,\"module\":\"m\",\"target\":\"rust\",\"files\":[{\"path\":\"b.rs\",\"hashBefore\":null,\"hashAfter\":\"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\"}]}\n",
        )
        .as_bytes(),
    );
    write_at(
        root,
        "map.json",
        format!(
            "{{\"version\":2,\"prompts\":{{}},\"files\":{{\"a.rs\":{{\"hash\":\"{A64}\"}},\"b.rs\":{{\"hash\":\"{B64}\"}}}}}}"
        )
        .as_bytes(),
    );
}

fn root_mixed(root: &std::path::Path) {
    write_at(
        root,
        "journal.jsonl",
        concat!(
            "{\"gen\":1,\"module\":\"m\",\"target\":\"rust\",\"files\":[{\"path\":\"a.rs\",\"hashBefore\":null,\"hashAfter\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"}]}\n",
            "{\"gen\":2,\"module\":\"m\",\"target\":\"rust\",\"files\":[{\"path\":\"b.rs\",\"hashBefore\":\"eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee\",\"hashAfter\":\"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\"}]}\n",
            "{\"gen\":3,\"module\":\"m\",\"target\":\"rust\",\"files\":[{\"path\":\"c.rs\",\"hashBefore\":null,\"hashAfter\":\"1111111111111111111111111111111111111111111111111111111111111111\"}]}\n",
            "{\"gen\":4,\"module\":\"m\",\"target\":\"rust\",\"files\":[{\"path\":\"c.rs\",\"hashBefore\":\"9999999999999999999999999999999999999999999999999999999999999999\",\"hashAfter\":\"2222222222222222222222222222222222222222222222222222222222222222\"}]}\n",
            "{\"gen\":5,\"module\":\"m\",\"target\":\"rust\",\"files\":[{\"path\":\"d.rs\",\"hashBefore\":null,\"hashAfter\":\"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd\"}]}\n",
            "{ this is not valid json\n",
        )
        .as_bytes(),
    );
    write_at(
        root,
        "map.json",
        format!(
            "{{\"version\":2,\"prompts\":{{}},\"files\":{{\"a.rs\":{{\"hash\":\"{A64}\"}},\"b.rs\":{{\"hash\":\"{B64}\"}},\"c.rs\":{{\"hash\":\"{H2_64}\"}},\"d.rs\":{{\"hash\":\"{F64}\"}}}}}}"
        )
        .as_bytes(),
    );
}

fn root_proceed(root: &std::path::Path) {
    write_at(
        root,
        "journal.jsonl",
        format!(
            "{{\"gen\":1,\"module\":\"greeting\",\"target\":\"rust\",\"files\":[{{\"path\":\".napl/src/rust/greeting.rs\",\"hashBefore\":null,\"hashAfter\":\"{A64}\"}}]}}\n"
        )
        .as_bytes(),
    );
    write_at(
        root,
        "map.json",
        format!(
            "{{\"version\":2,\"prompts\":{{\"greeting\":{{\"module\":\"greeting\",\"targets\":{{\"rust\":{{\"promptHashAtGen\":\"{A64}\",\"files\":[\".napl/src/rust/greeting.rs\"]}}}}}}}},\"files\":{{\".napl/src/rust/greeting.rs\":{{\"target\":\"rust\",\"hash\":\"{A64}\",\"prompts\":[\"greeting\"]}}}}}}"
        )
        .as_bytes(),
    );
    write_at(root, "greeting.napl", PROMPT_GREETING);
    write_at(root, ".napl/src/rust/greeting.rs", GENERATED_GREETING);
    write_at(root, ".napl/mapl/greeting.mapl", MAPL_GREETING);
    write_at(
        root,
        ".napl/attribution/greeting.yaml",
        ATTRIBUTION_GREETING,
    );
}

fn root_current_only(root: &std::path::Path) {
    write_at(root, "journal.jsonl", b"");
    write_at(
        root,
        "map.json",
        format!(
            "{{\"version\":2,\"prompts\":{{\"greeting\":{{\"module\":\"greeting\",\"targets\":{{\"rust\":{{\"files\":[\".napl/src/rust/greeting.rs\"]}}}}}}}},\"files\":{{\".napl/src/rust/greeting.rs\":{{\"hash\":\"{A64}\"}}}}}}"
        )
        .as_bytes(),
    );
    write_at(root, "greeting.napl", PROMPT_GREETING);
    write_at(root, ".napl/src/rust/greeting.rs", GENERATED_GREETING);
    write_at(root, ".napl/mapl/greeting.mapl", MAPL_GREETING);
    write_at(
        root,
        ".napl/attribution/greeting.yaml",
        ATTRIBUTION_GREETING,
    );
}

fn prompt_paths_greeting() -> BTreeMap<String, String> {
    let mut mapping = BTreeMap::new();
    mapping.insert("greeting".to_string(), "greeting.napl".to_string());
    mapping
}

fn sanctioned_current_only() -> migrate_core::AuditResult {
    migrate_core::AuditResult {
        entries: 0,
        corrupt_lines: Vec::new(),
        chains: BTreeMap::new(),
        current_state_only: vec!["greeting".to_string()],
    }
}

fn sanctioned_proceed() -> migrate_core::AuditResult {
    let mut chains = BTreeMap::new();
    chains.insert(
        ".napl/src/rust/greeting.rs".to_string(),
        store_objects::LegacyClassification::Exact,
    );
    migrate_core::AuditResult {
        entries: 1,
        corrupt_lines: Vec::new(),
        chains,
        current_state_only: Vec::new(),
    }
}

fn envelope_payload(object: &[u8]) -> Vec<u8> {
    let split = object
        .iter()
        .position(|byte| *byte == b'\n')
        .expect("the envelope carries a header line");
    object[split + 1..].to_vec()
}

fn regular_files(dir: &std::path::Path, prefix: &str, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).expect("the destination directory is readable") {
        let entry = entry.expect("the directory entry is readable");
        let name = entry.file_name().to_string_lossy().into_owned();
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let kind = entry.file_type().expect("the entry type is readable");
        if kind.is_dir() {
            regular_files(&entry.path(), &rel, found);
        } else {
            found.push(rel);
        }
    }
}

fn store_min() -> migrate_core::StagedStore {
    let snapshot_payload = format!(
        "{{\"parents\":[\"{ZERO64}\"],\"root\":{{\"greeting\":{{\"eventHead\":\"65407002b376af4c707dbab5e9a668c743cffb1bd14ef427ca64cf49be8c4fff\",\"moduleState\":\"e4351cea324d75b2362a7321008ddc4d9b98b0ea13f57650445dab61bb0aa272\"}}}},\"seq\":2}}\n"
    );
    let mut snapshot_envelope = b"napl-store snapshot v1 271\n".to_vec();
    snapshot_envelope.extend_from_slice(snapshot_payload.as_bytes());

    let blob_payload = format!(
        "{{\"gen\":1,\"module\":\"greeting\",\"target\":\"rust\",\"files\":[{{\"path\":\"g.rs\",\"hashBefore\":null,\"hashAfter\":\"{H2_64}\"}}]}}"
    );
    let mut blob_envelope = b"napl-store blob v1 168\n".to_vec();
    blob_envelope.extend_from_slice(blob_payload.as_bytes());

    let mut objects = BTreeMap::new();
    objects.insert(NAME_SNAP.to_string(), snapshot_envelope);
    objects.insert(NAME_BLOB.to_string(), blob_envelope);
    migrate_core::StagedStore {
        objects,
        head: NAME_SNAP.to_string(),
    }
}

#[test]
fn map_view_parses_the_fields_this_module_reads() {
    let view = parse_map(MAP_VIEW).expect("the map fixture parses");

    let mut expected_hashes = BTreeMap::new();
    expected_hashes.insert("a.rs".to_string(), A64.to_string());
    expected_hashes.insert(".napl/src/rust/greeting.rs".to_string(), B64.to_string());
    assert_eq!(view.current_hashes, expected_hashes);

    let mut expected_targets = BTreeMap::new();
    expected_targets.insert(
        "rust".to_string(),
        vec![".napl/src/rust/greeting.rs".to_string()],
    );
    assert_eq!(
        view.modules,
        vec![ModuleView {
            module: "greeting".to_string(),
            prompt_path: "prompts/greeting.md".to_string(),
            targets: expected_targets,
        }]
    );
}

#[test]
fn map_bad_is_rejected_as_malformed() {
    let error = parse_map(MAP_BAD).expect_err("the bad map fixture is rejected");
    assert!(matches!(error, MigrateIoError::MalformedMap(_)));
}

#[test]
fn root_clean_renders_the_clean_report() {
    let dir = tempfile::tempdir().expect("a temporary root");
    root_clean(dir.path());

    let report = run_audit(dir.path()).expect("the clean root audits");
    assert_eq!(
        report,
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
fn root_mixed_renders_the_anomaly_report() {
    let dir = tempfile::tempdir().expect("a temporary root");
    root_mixed(dir.path());

    let report = run_audit(dir.path()).expect("the mixed root audits");
    assert_eq!(
        report,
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
fn name_snap_shards_into_its_object_path() {
    assert_eq!(object_path(NAME_SNAP), NAME_SNAP_PATH);
}

#[test]
fn store_min_materializes_its_objects_and_head() {
    let dir = tempfile::tempdir().expect("a temporary dest");
    let staged = store_min();
    materialize_staged_store(&staged, dir.path()).expect("the store materializes");

    assert_eq!(
        std::fs::read(dir.path().join(NAME_SNAP_PATH)).expect("the snapshot object is written"),
        staged.objects[NAME_SNAP]
    );
    assert_eq!(
        std::fs::read(dir.path().join(NAME_BLOB_PATH)).expect("the blob object is written"),
        staged.objects[NAME_BLOB]
    );
    assert_eq!(
        std::fs::read(dir.path().join("HEAD")).expect("HEAD is written"),
        format!("{NAME_SNAP}\n").into_bytes()
    );
}

#[test]
fn seed_greeting_seeds_its_module_state_and_objects() {
    let generated = vec![GeneratedFile {
        path: "greeting.rs".to_string(),
        bytes: GENERATED_GREETING.to_vec(),
        mode: store_tree::FILE_MODE,
    }];
    let canonical = canonical_attribution_greeting();
    let seeded = seed_module_state(
        PROMPT_GREETING,
        Some(MAPL_GREETING),
        None,
        "rust",
        &generated,
        Some(&canonical),
    );

    assert_eq!(seeded.state.prompt_blob, PROMPT_BLOB_NAME);
    assert_eq!(seeded.state.mapl, Some(MAPL_BLOB_NAME.to_string()));
    assert_eq!(seeded.state.ir, None);
    let artifacts = &seeded.state.targets["rust"];
    let attribution_blob_name = store_hash::object_name(store_hash::ObjectKind::Blob, &canonical);
    assert_eq!(artifacts.attribution, Some(attribution_blob_name.clone()));

    let prompt = String::from_utf8(PROMPT_GREETING.to_vec()).expect("the prompt is UTF-8");
    let index = store_blocks::segment(&prompt, store_blocks::SEG_VERSION);
    let block_index_name = store_blocks::block_index_object_name(&index);
    assert_eq!(seeded.state.block_index, block_index_name);

    let built = store_tree::build_tree(&[store_tree::TreeFile {
        path: "greeting.rs".to_string(),
        hash: GENERATED_BLOB_NAME.to_string(),
        mode: store_tree::FILE_MODE,
    }])
    .expect("the one-file tree builds");
    assert_eq!(artifacts.generated_tree, built.root);

    assert!(seeded.objects.contains_key(PROMPT_BLOB_NAME));
    assert!(seeded.objects.contains_key(MAPL_BLOB_NAME));
    assert!(seeded.objects.contains_key(&attribution_blob_name));
    assert!(seeded.objects.contains_key(GENERATED_BLOB_NAME));
    assert!(seeded.objects.contains_key(&block_index_name));
    assert!(seeded.objects.contains_key(&built.root));
    assert!(!seeded
        .objects
        .contains_key(&store_objects::module_state_object_name(&seeded.state)));
}

#[test]
fn genesis_parent_is_sixty_four_zeros() {
    assert_eq!(
        GENESIS_PARENT,
        "0000000000000000000000000000000000000000000000000000000000000000"
    );
}

#[test]
fn mig_dirty_refuses_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("a temporary root");
    let dest = tempfile::tempdir().expect("a temporary dest");
    root_clean(dir.path());
    let sanctioned = migrate_core::AuditResult {
        entries: 0,
        corrupt_lines: Vec::new(),
        chains: BTreeMap::new(),
        current_state_only: Vec::new(),
    };

    let outcome = run_migrate(
        dir.path(),
        dest.path(),
        true,
        &sanctioned,
        &BTreeMap::new(),
    )
    .expect("the dirty run completes");
    assert_eq!(outcome, MigrateOutcome::RefusedDirty);
    assert!(!dest.path().join("HEAD").exists());
    assert!(!dest.path().join("objects").exists());
}

#[test]
fn mig_abort_reports_the_offending_keys_and_writes_nothing() {
    let dir = tempfile::tempdir().expect("a temporary root");
    let dest = tempfile::tempdir().expect("a temporary dest");
    write_at(
        dir.path(),
        "journal.jsonl",
        format!(
            "{{\"gen\":1,\"module\":\"m\",\"target\":\"rust\",\"files\":[{{\"path\":\"c.rs\",\"hashBefore\":null,\"hashAfter\":\"{A64}\"}}]}}\n"
        )
        .as_bytes(),
    );
    write_at(
        dir.path(),
        "map.json",
        format!("{{\"version\":2,\"prompts\":{{}},\"files\":{{\"c.rs\":{{\"hash\":\"{B64}\"}}}}}}")
            .as_bytes(),
    );

    let mut chains = BTreeMap::new();
    chains.insert(
        "c.rs".to_string(),
        store_objects::LegacyClassification::InconsistentBefore,
    );
    let sanctioned = migrate_core::AuditResult {
        entries: 1,
        corrupt_lines: Vec::new(),
        chains,
        current_state_only: Vec::new(),
    };

    let outcome = run_migrate(
        dir.path(),
        dest.path(),
        false,
        &sanctioned,
        &BTreeMap::new(),
    )
    .expect("the abort run completes");
    assert_eq!(outcome, MigrateOutcome::Aborted(vec!["c.rs".to_string()]));
    assert!(!dest.path().join("HEAD").exists());
    assert!(!dest.path().join("objects").exists());
}

#[test]
fn mig_proceed_migrates_the_clean_single_module_root() {
    let dir = tempfile::tempdir().expect("a temporary root");
    let dest = tempfile::tempdir().expect("a temporary dest");
    root_proceed(dir.path());
    let sanctioned = sanctioned_proceed();

    let outcome = run_migrate(
        dir.path(),
        dest.path(),
        false,
        &sanctioned,
        &prompt_paths_greeting(),
    )
    .expect("the proceeding run completes");
    let MigrateOutcome::Migrated { head, .. } = &outcome else {
        panic!("the clean root migrates, got {outcome:?}");
    };
    assert_eq!(
        std::fs::read(dest.path().join("HEAD")).expect("HEAD is written"),
        format!("{head}\n").into_bytes()
    );
    assert!(dest
        .path()
        .join("objects/45/b2871a9dd98a8c943d93e345cba9f284f39aec307f3d9c9530561f3ce2382f")
        .exists());
    assert_eq!(
        object_path(PROMPT_BLOB_NAME),
        "objects/45/b2871a9dd98a8c943d93e345cba9f284f39aec307f3d9c9530561f3ce2382f"
    );

    let snapshot =
        std::fs::read(dest.path().join(object_path(head))).expect("the head snapshot is written");
    let payload: serde_json::Value = serde_json::from_slice(&envelope_payload(&snapshot))
        .expect("the snapshot payload is json");
    let module_state_name = payload["root"]["greeting"]["moduleState"]
        .as_str()
        .expect("the root entry names a module state object");
    let module_state_object = std::fs::read(dest.path().join(object_path(module_state_name)))
        .expect("the module state object is written");
    let state: store_objects::ModuleState =
        serde_json::from_slice(&envelope_payload(&module_state_object))
            .expect("the module state payload is a module state");

    let expected = store_tree::build_tree(&[store_tree::TreeFile {
        path: "greeting.rs".to_string(),
        hash: GENERATED_BLOB_NAME.to_string(),
        mode: store_tree::FILE_MODE,
    }])
    .expect("the tree-relative tree builds");
    assert_eq!(state.targets["rust"].generated_tree, expected.root);

    let attribution_name = state.targets["rust"]
        .attribution
        .as_deref()
        .expect("the migrated target carries an attribution blob");
    let attribution_object = std::fs::read(dest.path().join(object_path(attribution_name)))
        .expect("the attribution blob object is written");
    let payload = envelope_payload(&attribution_object);
    assert_eq!(payload, canonical_attribution_greeting());
    let value: serde_json::Value =
        serde_json::from_slice(&payload).expect("the attribution blob payload is json");
    assert_eq!(
        store_diff::validate_attribution(value).expect("the payload validates as an attribution"),
        attribution_document()
    );
}

#[test]
fn path_reject_absolute_refuses_an_absolute_rel() {
    let dir = tempfile::tempdir().expect("a temporary root");
    write_at(dir.path(), "inside.txt", b"inside\n");
    let absolute = dir.path().join("inside.txt").to_string_lossy().into_owned();

    let bytes = read_bytes_at(dir.path(), &absolute).expect_err("an absolute rel is refused");
    assert!(matches!(bytes, MigrateIoError::Io(_)));
    let text = read_to_string_at(dir.path(), &absolute).expect_err("an absolute rel is refused");
    assert!(matches!(text, MigrateIoError::Io(_)));
}

#[test]
fn path_reject_escape_refuses_a_parent_climb() {
    let outer = tempfile::tempdir().expect("a temporary outer directory");
    write_at(outer.path(), "escape.txt", b"above\n");
    let root = outer.path().join("root");
    std::fs::create_dir_all(&root).expect("the root directory is creatable");

    let bytes = read_bytes_at(&root, "../escape.txt").expect_err("a parent climb is refused");
    assert!(matches!(bytes, MigrateIoError::Io(_)));
    let text = read_to_string_at(&root, "../escape.txt").expect_err("a parent climb is refused");
    assert!(matches!(text, MigrateIoError::Io(_)));
}

#[test]
fn mat_no_partial_leaves_only_the_objects_and_head() {
    let dir = tempfile::tempdir().expect("a temporary dest");
    let staged = store_min();
    materialize_staged_store(&staged, dir.path()).expect("the store materializes");

    assert_eq!(
        std::fs::read(dir.path().join("HEAD")).expect("HEAD is written"),
        format!("{NAME_SNAP}\n").into_bytes()
    );

    let mut found = Vec::new();
    regular_files(dir.path(), "", &mut found);
    found.sort();
    let mut expected = vec![
        "HEAD".to_string(),
        NAME_SNAP_PATH.to_string(),
        NAME_BLOB_PATH.to_string(),
    ];
    expected.sort();
    assert_eq!(found, expected);
    assert_eq!(
        found
            .iter()
            .filter(|path| path.as_str() != "HEAD"
                && path.as_str() != NAME_SNAP_PATH
                && path.as_str() != NAME_BLOB_PATH)
            .count(),
        0
    );
}

#[test]
fn mig_opt_unreadable_surfaces_the_io_error() {
    let dir = tempfile::tempdir().expect("a temporary root");
    let dest = tempfile::tempdir().expect("a temporary dest");
    root_proceed(dir.path());
    let mapl = dir.path().join(".napl/mapl/greeting.mapl");
    std::fs::remove_file(&mapl).expect("the mapl fixture is removable");
    std::os::unix::fs::symlink("greeting.mapl", &mapl).expect("the symlink loop is creatable");

    let error = run_migrate(
        dir.path(),
        dest.path(),
        false,
        &sanctioned_proceed(),
        &prompt_paths_greeting(),
    )
    .expect_err("the unreadable optional artifact is an error");
    assert!(matches!(error, MigrateIoError::Io(_)));
}

#[test]
fn mig_current_only_reaches_the_head_through_the_genesis_parent() {
    let dir = tempfile::tempdir().expect("a temporary root");
    let dest = tempfile::tempdir().expect("a temporary dest");
    root_current_only(dir.path());

    let report = run_audit(dir.path()).expect("the current-state-only root audits");
    assert_eq!(
        report,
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

    let outcome = run_migrate(
        dir.path(),
        dest.path(),
        false,
        &sanctioned_current_only(),
        &prompt_paths_greeting(),
    )
    .expect("the current-state-only root migrates");
    assert!(matches!(outcome, MigrateOutcome::Migrated { .. }));

    let head_file = std::fs::read_to_string(dest.path().join("HEAD")).expect("HEAD is written");
    let head = head_file
        .strip_suffix('\n')
        .expect("HEAD carries one trailing newline");
    let snapshot = std::fs::read(dest.path().join(object_path(head)))
        .expect("the head snapshot object is written");
    let split = snapshot
        .iter()
        .position(|byte| *byte == b'\n')
        .expect("the envelope carries a header line");
    let payload: serde_json::Value =
        serde_json::from_slice(&snapshot[split + 1..]).expect("the snapshot payload is json");

    let entry = &payload["root"]["greeting"];
    assert_eq!(
        entry["eventHead"],
        serde_json::Value::String(ZERO64.to_string())
    );
    let module_state = entry["moduleState"]
        .as_str()
        .expect("the root entry names a module state object");
    assert!(dest.path().join(object_path(module_state)).exists());
}

#[test]
fn mig_current_only_downstream_is_consumable_by_the_reducer() {
    let dir = tempfile::tempdir().expect("a temporary root");
    let dest = tempfile::tempdir().expect("a temporary dest");
    root_current_only(dir.path());

    let outcome = run_migrate(
        dir.path(),
        dest.path(),
        false,
        &sanctioned_current_only(),
        &prompt_paths_greeting(),
    )
    .expect("the current-state-only root migrates");
    assert!(matches!(outcome, MigrateOutcome::Migrated { .. }));

    let provider = store_io::DiskProvider::open(dest.path());
    let observed = store_reduce::Observed {
        prompt_blob: None,
        generated_tree: None,
    };
    let classification = store_reduce::classify(&provider, "greeting", "rust", &observed)
        .expect("the reducer classifies the migrated module");
    assert_eq!(
        classification,
        store_reduce::Classification::CurrentStateOnly
    );

    let graph = store_reduce::event_graph(&provider, "greeting")
        .expect("the reducer walks the empty event chain");
    assert!(graph.is_empty());
}
