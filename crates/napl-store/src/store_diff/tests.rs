use std::collections::BTreeMap;

use serde_json::{json, Value};

use super::*;

const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const C: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const D: &str = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
const S1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const S2: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const S3: &str = "3333333333333333333333333333333333333333333333333333333333333333";
const S4: &str = "4444444444444444444444444444444444444444444444444444444444444444";
const ZERO: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const HASH_E: &str = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const HASH_F: &str = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";

fn atom(
    atom_index: u32,
    content_hash: &str,
    byte_start: u32,
    byte_end: u32,
    line_start: u32,
    line_end: u32,
) -> store_blocks::AtomRecord {
    store_blocks::AtomRecord {
        atom_index,
        content_hash: content_hash.to_string(),
        byte_start,
        byte_end,
        line_start,
        line_end,
    }
}

fn sub(
    parent_atom_index: u32,
    sub_index: u32,
    content_hash: &str,
    byte_start: u32,
    byte_end: u32,
    line_start: u32,
    line_end: u32,
) -> store_blocks::SubSpanRecord {
    store_blocks::SubSpanRecord {
        parent_atom_index,
        sub_index,
        content_hash: content_hash.to_string(),
        byte_start,
        byte_end,
        line_start,
        line_end,
    }
}

fn index(
    atoms: Vec<store_blocks::AtomRecord>,
    sub_spans: Vec<store_blocks::SubSpanRecord>,
) -> store_blocks::BlockIndex {
    store_blocks::BlockIndex {
        seg_version: 1,
        atoms,
        sub_spans,
    }
}

fn diff_ins_old() -> (store_blocks::BlockIndex, &'static str) {
    (
        index(
            vec![
                atom(0, A, 0, 12, 1, 1),
                atom(1, B, 12, 23, 2, 2),
                atom(2, C, 23, 35, 3, 3),
            ],
            Vec::new(),
        ),
        "Alpha line.\nBeta line.\nGamma line.\n",
    )
}

fn diff_ins_new() -> (store_blocks::BlockIndex, &'static str) {
    (
        index(
            vec![
                atom(0, D, 0, 11, 1, 1),
                atom(1, A, 11, 23, 2, 2),
                atom(2, B, 23, 34, 3, 3),
                atom(3, C, 34, 46, 4, 4),
            ],
            Vec::new(),
        ),
        "Zeta line.\nAlpha line.\nBeta line.\nGamma line.\n",
    )
}

fn diff_subdiff_old() -> (store_blocks::BlockIndex, &'static str) {
    (
        index(
            vec![atom(0, A, 0, 22, 1, 1)],
            vec![sub(0, 0, S1, 0, 11, 1, 1), sub(0, 1, S2, 11, 22, 1, 1)],
        ),
        "A cat sat. A dog ran.\n",
    )
}

fn diff_subdiff_new() -> (store_blocks::BlockIndex, &'static str) {
    (
        index(
            vec![atom(0, B, 0, 22, 1, 1)],
            vec![sub(0, 0, S1, 0, 11, 1, 1), sub(0, 1, S3, 11, 22, 1, 1)],
        ),
        "A cat sat. A fox ran.\n",
    )
}

fn diff_degrade_old() -> (store_blocks::BlockIndex, &'static str) {
    (
        index(
            vec![atom(0, A, 0, 18, 1, 1)],
            vec![sub(0, 0, S4, 0, 18, 1, 1)],
        ),
        "Single line only.\n",
    )
}

fn diff_degrade_new() -> (store_blocks::BlockIndex, &'static str) {
    (
        index(
            vec![atom(0, B, 0, 33, 1, 1)],
            vec![sub(0, 0, S1, 0, 18, 1, 1), sub(0, 1, S2, 18, 33, 1, 1)],
        ),
        "Single line only. And more text.\n",
    )
}

fn diff_remove_old() -> (store_blocks::BlockIndex, &'static str) {
    (
        index(
            vec![atom(0, A, 0, 12, 1, 1), atom(1, B, 12, 23, 2, 2)],
            Vec::new(),
        ),
        "Alpha line.\nBeta line.\n",
    )
}

fn diff_remove_new() -> (store_blocks::BlockIndex, &'static str) {
    (
        index(vec![atom(0, A, 0, 12, 1, 1)], Vec::new()),
        "Alpha line.\n",
    )
}

fn own_coarsen() -> (store_blocks::BlockIndex, Attribution) {
    (
        index(
            vec![atom(0, A, 0, 22, 1, 1)],
            vec![sub(0, 0, S1, 0, 11, 1, 1), sub(0, 1, S2, 11, 22, 1, 1)],
        ),
        Attribution {
            module: "greeting".to_string(),
            target: "rust".to_string(),
            entries: vec![OwnershipEntry {
                prompt_lines: [1, 1],
                file: "greeting.rs".to_string(),
                lines: [1, 1],
                note: "whole line".to_string(),
            }],
        },
    )
}

fn own_unique() -> (store_blocks::BlockIndex, Attribution) {
    (
        index(
            vec![atom(0, A, 0, 22, 1, 2)],
            vec![sub(0, 0, S1, 0, 11, 1, 1), sub(0, 1, S2, 11, 22, 2, 2)],
        ),
        Attribution {
            module: "greeting".to_string(),
            target: "rust".to_string(),
            entries: vec![OwnershipEntry {
                prompt_lines: [2, 2],
                file: "greeting.rs".to_string(),
                lines: [5, 7],
                note: "second".to_string(),
            }],
        },
    )
}

fn own_nosub() -> (store_blocks::BlockIndex, Attribution) {
    (
        index(vec![atom(0, A, 0, 10, 1, 1)], Vec::new()),
        Attribution {
            module: "greeting".to_string(),
            target: "rust".to_string(),
            entries: vec![OwnershipEntry {
                prompt_lines: [1, 1],
                file: "greeting.rs".to_string(),
                lines: [1, 1],
                note: "heading".to_string(),
            }],
        },
    )
}

fn rich_old_index() -> store_blocks::BlockIndex {
    index(
        vec![atom(0, A, 0, 22, 1, 2)],
        vec![sub(0, 0, S1, 0, 11, 1, 1), sub(0, 1, S2, 11, 22, 2, 2)],
    )
}

fn rich_new_index() -> store_blocks::BlockIndex {
    index(
        vec![atom(0, ZERO, 0, 22, 1, 2)],
        vec![sub(0, 0, S1, 0, 11, 1, 1), sub(0, 1, S3, 11, 22, 2, 2)],
    )
}

fn rich_attribution() -> Attribution {
    Attribution {
        module: "greeting".to_string(),
        target: "rust".to_string(),
        entries: vec![OwnershipEntry {
            prompt_lines: [2, 2],
            file: "greeting.rs".to_string(),
            lines: [2, 2],
            note: "greet".to_string(),
        }],
    }
}

fn rich_trees() -> (String, String, BTreeMap<String, store_tree::Tree>) {
    let old = store_tree::build_tree(&[
        store_tree::TreeFile {
            path: "greeting.rs".to_string(),
            hash: A.to_string(),
            mode: 33188,
        },
        store_tree::TreeFile {
            path: "extra.rs".to_string(),
            hash: HASH_E.to_string(),
            mode: 33188,
        },
    ])
    .expect("the old rich tree builds");
    let new = store_tree::build_tree(&[
        store_tree::TreeFile {
            path: "greeting.rs".to_string(),
            hash: B.to_string(),
            mode: 33188,
        },
        store_tree::TreeFile {
            path: "extra.rs".to_string(),
            hash: HASH_F.to_string(),
            mode: 33188,
        },
    ])
    .expect("the new rich tree builds");

    let mut objects = BTreeMap::new();
    objects.extend(old.objects.clone());
    objects.extend(new.objects.clone());
    (old.root, new.root, objects)
}

fn bd_empty() -> Bundle {
    Bundle {
        module: "greeting".to_string(),
        prompt_changes: Vec::new(),
        owned_old: Vec::new(),
        owned_new: Vec::new(),
        unowned: Vec::new(),
    }
}

fn bd_rich() -> Bundle {
    let old_index = rich_old_index();
    let new_index = rich_new_index();
    let prompt_changes = diff_prompt(
        &old_index,
        "A cat sat.\nA dog ran.\n",
        &new_index,
        "A cat sat.\nA fox ran.\n",
    );
    let (old_root, new_root, objects) = rich_trees();
    build_bundle(
        "greeting",
        &prompt_changes,
        &old_index,
        &rich_attribution(),
        &new_index,
        &rich_attribution(),
        Some(&old_root),
        Some(&new_root),
        &objects,
    )
    .expect("the rich bundle builds")
}

fn bd_empty_json() -> Value {
    serde_json::to_value(bd_empty()).expect("the empty bundle serializes")
}

fn bd_rich_json() -> Value {
    serde_json::to_value(bd_rich()).expect("the rich bundle serializes")
}

fn attribution_json() -> Value {
    json!({
        "module": "greeting",
        "target": "rust",
        "entries": [
            {
                "promptLines": [2, 2],
                "file": "greeting.rs",
                "lines": [2, 2],
                "note": "greet"
            }
        ]
    })
}

const BD_EMPTY_BYTES: &str =
    "{\"module\":\"greeting\",\"ownedNew\":[],\"ownedOld\":[],\"promptChanges\":[],\"unowned\":[]}\n";

const BD_EMPTY_NAME: &str = "6dc9ca1a0fe393bbed56cce83d42aadded789fac58c3f5ef22d2c13bf25d1bdc";

const BD_RICH_BYTES: &str = concat!(
    "{\"module\":\"greeting\",",
    "\"ownedNew\":[{\"file\":\"greeting.rs\",\"lineEnd\":2,\"lineStart\":2,\"note\":\"greet\",",
    "\"owner\":{\"atomIndex\":0,\"level\":\"subSpan\",\"subIndex\":1}}],",
    "\"ownedOld\":[{\"file\":\"greeting.rs\",\"lineEnd\":2,\"lineStart\":2,\"note\":\"greet\",",
    "\"owner\":{\"atomIndex\":0,\"level\":\"subSpan\",\"subIndex\":1}}],",
    "\"promptChanges\":[{\"change\":\"modified\",\"level\":\"subSpan\",",
    "\"new\":{\"atomIndex\":0,\"contentHash\":\"3333333333333333333333333333333333333333333333333333333333333333\",",
    "\"lineEnd\":2,\"lineStart\":2,\"subIndex\":1,\"text\":\"A fox ran.\\n\"},",
    "\"old\":{\"atomIndex\":0,\"contentHash\":\"2222222222222222222222222222222222222222222222222222222222222222\",",
    "\"lineEnd\":2,\"lineStart\":2,\"subIndex\":1,\"text\":\"A dog ran.\\n\"}}],",
    "\"unowned\":[{\"change\":\"modified\",",
    "\"newHash\":\"ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff\",\"newMode\":33188,",
    "\"oldHash\":\"eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee\",\"oldMode\":33188,",
    "\"path\":\"extra.rs\"}]}\n"
);

const BD_RICH_NAME: &str = "8e42bc109b1229962ccfcecb1aced8316d00145d46129e88e4c0fc71c7f2eee7";

#[test]
fn change_kind_added_serializes_to_added() {
    assert_eq!(
        serde_json::to_value(ChangeKind::Added).unwrap(),
        json!("added")
    );
}

#[test]
fn change_kind_removed_serializes_to_removed() {
    assert_eq!(
        serde_json::to_value(ChangeKind::Removed).unwrap(),
        json!("removed")
    );
}

#[test]
fn change_kind_modified_serializes_to_modified() {
    assert_eq!(
        serde_json::to_value(ChangeKind::Modified).unwrap(),
        json!("modified")
    );
}

#[test]
fn block_level_atom_serializes_to_atom() {
    assert_eq!(
        serde_json::to_value(BlockLevel::Atom).unwrap(),
        json!("atom")
    );
}

#[test]
fn block_level_sub_span_serializes_to_sub_span() {
    assert_eq!(
        serde_json::to_value(BlockLevel::SubSpan).unwrap(),
        json!("subSpan")
    );
}

#[test]
fn added_deserializes_to_change_kind_added() {
    let parsed: ChangeKind = serde_json::from_value(json!("added")).unwrap();
    assert_eq!(parsed, ChangeKind::Added);
}

#[test]
fn sub_span_deserializes_to_block_level_sub_span() {
    let parsed: BlockLevel = serde_json::from_value(json!("subSpan")).unwrap();
    assert_eq!(parsed, BlockLevel::SubSpan);
}

#[test]
fn bd_empty_renders_its_pinned_canonical_bytes() {
    assert_eq!(bundle_bytes(&bd_empty()), BD_EMPTY_BYTES.as_bytes());
}

#[test]
fn bd_empty_names_its_pinned_blob() {
    assert_eq!(bundle_blob_name(&bd_empty()), BD_EMPTY_NAME);
}

#[test]
fn bd_empty_round_trips_through_its_canonical_bytes() {
    let bundle = bd_empty();
    let bytes = bundle_bytes(&bundle);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(validate_bundle(parsed), Ok(bundle));
}

#[test]
fn bd_rich_renders_its_pinned_canonical_bytes() {
    assert_eq!(bundle_bytes(&bd_rich()), BD_RICH_BYTES.as_bytes());
}

#[test]
fn bd_rich_names_its_pinned_blob() {
    assert_eq!(bundle_blob_name(&bd_rich()), BD_RICH_NAME);
}

#[test]
fn bd_rich_round_trips_through_its_canonical_bytes() {
    let bundle = bd_rich();
    let bytes = bundle_bytes(&bundle);
    let parsed: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(validate_bundle(parsed), Ok(bundle));
}

#[test]
fn unknown_top_level_bundle_field_is_malformed() {
    let mut value = bd_empty_json();
    value["bogus"] = json!(1);
    assert!(matches!(
        validate_bundle(value),
        Err(StoreDiffError::Malformed(_))
    ));
}

#[test]
fn unknown_changed_block_field_is_malformed() {
    let mut value = bd_rich_json();
    value["promptChanges"][0]["bogus"] = json!(1);
    assert!(matches!(
        validate_bundle(value),
        Err(StoreDiffError::Malformed(_))
    ));
}

#[test]
fn unknown_occurrence_side_field_is_malformed() {
    let mut value = bd_rich_json();
    value["promptChanges"][0]["old"]["bogus"] = json!(1);
    assert!(matches!(
        validate_bundle(value),
        Err(StoreDiffError::Malformed(_))
    ));
}

#[test]
fn unknown_owner_field_is_malformed() {
    let mut value = bd_rich_json();
    value["ownedNew"][0]["owner"]["bogus"] = json!(1);
    assert!(matches!(
        validate_bundle(value),
        Err(StoreDiffError::Malformed(_))
    ));
}

#[test]
fn unknown_ownership_record_field_is_malformed() {
    let mut value = bd_rich_json();
    value["ownedNew"][0]["bogus"] = json!(1);
    assert!(matches!(
        validate_bundle(value),
        Err(StoreDiffError::Malformed(_))
    ));
}

#[test]
fn unknown_code_change_field_is_malformed() {
    let mut value = bd_rich_json();
    value["unowned"][0]["bogus"] = json!(1);
    assert!(matches!(
        validate_bundle(value),
        Err(StoreDiffError::Malformed(_))
    ));
}

#[test]
fn unknown_top_level_attribution_field_is_malformed() {
    let mut value = attribution_json();
    value["bogus"] = json!(1);
    assert!(matches!(
        validate_attribution(value),
        Err(StoreDiffError::Malformed(_))
    ));
}

#[test]
fn unknown_ownership_entry_field_is_malformed() {
    let mut value = attribution_json();
    value["entries"][0]["bogus"] = json!(1);
    assert!(matches!(
        validate_attribution(value),
        Err(StoreDiffError::Malformed(_))
    ));
}

#[test]
fn occurrence_side_content_hash_that_is_not_hex_is_malformed_hash() {
    let mut value = bd_rich_json();
    value["promptChanges"][0]["old"]["contentHash"] = json!("xyz");
    assert_eq!(validate_bundle(value), Err(StoreDiffError::MalformedHash));
}

#[test]
fn added_block_carrying_an_old_side_is_inconsistent_change() {
    let value = json!({
        "module": "greeting",
        "promptChanges": [
            {
                "change": "added",
                "level": "atom",
                "old": {
                    "atomIndex": 0,
                    "contentHash": A,
                    "text": "Alpha line.\n",
                    "lineStart": 1,
                    "lineEnd": 1
                },
                "new": {
                    "atomIndex": 0,
                    "contentHash": B,
                    "text": "Beta line.\n",
                    "lineStart": 1,
                    "lineEnd": 1
                }
            }
        ],
        "ownedOld": [],
        "ownedNew": [],
        "unowned": []
    });
    assert_eq!(
        validate_bundle(value),
        Err(StoreDiffError::InconsistentChange)
    );
}

#[test]
fn removed_block_carrying_a_new_side_is_inconsistent_change() {
    let value = json!({
        "module": "greeting",
        "promptChanges": [
            {
                "change": "removed",
                "level": "atom",
                "old": {
                    "atomIndex": 0,
                    "contentHash": A,
                    "text": "Alpha line.\n",
                    "lineStart": 1,
                    "lineEnd": 1
                },
                "new": {
                    "atomIndex": 0,
                    "contentHash": B,
                    "text": "Beta line.\n",
                    "lineStart": 1,
                    "lineEnd": 1
                }
            }
        ],
        "ownedOld": [],
        "ownedNew": [],
        "unowned": []
    });
    assert_eq!(
        validate_bundle(value),
        Err(StoreDiffError::InconsistentChange)
    );
}

#[test]
fn modified_block_missing_its_new_side_is_inconsistent_change() {
    let value = json!({
        "module": "greeting",
        "promptChanges": [
            {
                "change": "modified",
                "level": "atom",
                "old": {
                    "atomIndex": 0,
                    "contentHash": A,
                    "text": "Alpha line.\n",
                    "lineStart": 1,
                    "lineEnd": 1
                }
            }
        ],
        "ownedOld": [],
        "ownedNew": [],
        "unowned": []
    });
    assert_eq!(
        validate_bundle(value),
        Err(StoreDiffError::InconsistentChange)
    );
}

#[test]
fn atom_owner_carrying_a_sub_index_is_inconsistent_owner() {
    let mut value = bd_rich_json();
    value["ownedNew"][0]["owner"]["level"] = json!("atom");
    assert_eq!(
        validate_bundle(value),
        Err(StoreDiffError::InconsistentOwner)
    );
}

#[test]
fn sub_span_owner_missing_its_sub_index_is_inconsistent_owner() {
    let mut value = bd_rich_json();
    value["ownedNew"][0]["owner"]
        .as_object_mut()
        .unwrap()
        .remove("subIndex");
    assert_eq!(
        validate_bundle(value),
        Err(StoreDiffError::InconsistentOwner)
    );
}

#[test]
fn occurrence_side_with_descending_lines_is_invalid_line_range() {
    let mut value = bd_rich_json();
    value["promptChanges"][0]["old"]["lineStart"] = json!(9);
    assert_eq!(
        validate_bundle(value),
        Err(StoreDiffError::InvalidLineRange)
    );
}

#[test]
fn attribution_prompt_lines_descending_is_invalid_line_range() {
    let mut value = attribution_json();
    value["entries"][0]["promptLines"] = json!([4, 1]);
    assert_eq!(
        validate_attribution(value),
        Err(StoreDiffError::InvalidLineRange)
    );
}

#[test]
fn a_tree_root_absent_from_the_object_map_is_missing_object() {
    let old_index = rich_old_index();
    let new_index = rich_new_index();
    let objects: BTreeMap<String, store_tree::Tree> = BTreeMap::new();
    assert_eq!(
        build_bundle(
            "greeting",
            &[],
            &old_index,
            &rich_attribution(),
            &new_index,
            &rich_attribution(),
            Some(D),
            None,
            &objects,
        ),
        Err(StoreDiffError::MissingObject)
    );
}

#[test]
fn diff_ins_adds_one_atom_and_churns_no_suffix() {
    let (old_index, old_prompt) = diff_ins_old();
    let (new_index, new_prompt) = diff_ins_new();
    let blocks = diff_prompt(&old_index, old_prompt, &new_index, new_prompt);
    assert_eq!(
        blocks,
        vec![ChangedBlock {
            change: ChangeKind::Added,
            level: BlockLevel::Atom,
            old: None,
            new: Some(OccurrenceSide {
                atom_index: 0,
                sub_index: None,
                content_hash: D.to_string(),
                text: "Zeta line.\n".to_string(),
                line_start: 1,
                line_end: 1,
            }),
        }]
    );
    for anchored in [A, B, C] {
        for block in &blocks {
            for side in [block.old.as_ref(), block.new.as_ref()].into_iter().flatten() {
                assert_ne!(side.content_hash, anchored);
            }
        }
    }
}

#[test]
fn diff_subdiff_reports_one_modified_sub_span() {
    let (old_index, old_prompt) = diff_subdiff_old();
    let (new_index, new_prompt) = diff_subdiff_new();
    let blocks = diff_prompt(&old_index, old_prompt, &new_index, new_prompt);
    assert_eq!(
        blocks,
        vec![ChangedBlock {
            change: ChangeKind::Modified,
            level: BlockLevel::SubSpan,
            old: Some(OccurrenceSide {
                atom_index: 0,
                sub_index: Some(1),
                content_hash: S2.to_string(),
                text: "A dog ran.\n".to_string(),
                line_start: 1,
                line_end: 1,
            }),
            new: Some(OccurrenceSide {
                atom_index: 0,
                sub_index: Some(1),
                content_hash: S3.to_string(),
                text: "A fox ran.\n".to_string(),
                line_start: 1,
                line_end: 1,
            }),
        }]
    );
    for block in &blocks {
        for side in [block.old.as_ref(), block.new.as_ref()].into_iter().flatten() {
            assert_ne!(side.sub_index, Some(0));
        }
    }
}

#[test]
fn diff_degrade_falls_back_to_one_modified_atom() {
    let (old_index, old_prompt) = diff_degrade_old();
    let (new_index, new_prompt) = diff_degrade_new();
    let blocks = diff_prompt(&old_index, old_prompt, &new_index, new_prompt);
    assert_eq!(
        blocks,
        vec![ChangedBlock {
            change: ChangeKind::Modified,
            level: BlockLevel::Atom,
            old: Some(OccurrenceSide {
                atom_index: 0,
                sub_index: None,
                content_hash: A.to_string(),
                text: "Single line only.\n".to_string(),
                line_start: 1,
                line_end: 1,
            }),
            new: Some(OccurrenceSide {
                atom_index: 0,
                sub_index: None,
                content_hash: B.to_string(),
                text: "Single line only. And more text.\n".to_string(),
                line_start: 1,
                line_end: 1,
            }),
        }]
    );
    assert_eq!(blocks[0].level, BlockLevel::Atom);
}

#[test]
fn diff_remove_reports_one_removed_atom() {
    let (old_index, old_prompt) = diff_remove_old();
    let (new_index, new_prompt) = diff_remove_new();
    let blocks = diff_prompt(&old_index, old_prompt, &new_index, new_prompt);
    assert_eq!(
        blocks,
        vec![ChangedBlock {
            change: ChangeKind::Removed,
            level: BlockLevel::Atom,
            old: Some(OccurrenceSide {
                atom_index: 1,
                sub_index: None,
                content_hash: B.to_string(),
                text: "Beta line.\n".to_string(),
                line_start: 2,
                line_end: 2,
            }),
            new: None,
        }]
    );
}

#[test]
fn own_coarsen_coarsens_two_sentences_on_one_line_to_the_atom() {
    let (block_index, attribution) = own_coarsen();
    let records = resolve_ownership(&block_index, &attribution);
    assert_eq!(
        records,
        vec![OwnershipRecord {
            owner: OwnerRef {
                level: BlockLevel::Atom,
                atom_index: 0,
                sub_index: None,
            },
            file: "greeting.rs".to_string(),
            line_start: 1,
            line_end: 1,
            note: "whole line".to_string(),
        }]
    );
    assert_eq!(records[0].owner.level, BlockLevel::Atom);
}

#[test]
fn own_unique_owns_the_single_overlapped_sub_span() {
    let (block_index, attribution) = own_unique();
    let records = resolve_ownership(&block_index, &attribution);
    assert_eq!(
        records,
        vec![OwnershipRecord {
            owner: OwnerRef {
                level: BlockLevel::SubSpan,
                atom_index: 0,
                sub_index: Some(1),
            },
            file: "greeting.rs".to_string(),
            line_start: 5,
            line_end: 7,
            note: "second".to_string(),
        }]
    );
}

#[test]
fn own_nosub_falls_back_to_the_enclosing_atom() {
    let (block_index, attribution) = own_nosub();
    let records = resolve_ownership(&block_index, &attribution);
    assert_eq!(
        records,
        vec![OwnershipRecord {
            owner: OwnerRef {
                level: BlockLevel::Atom,
                atom_index: 0,
                sub_index: None,
            },
            file: "greeting.rs".to_string(),
            line_start: 1,
            line_end: 1,
            note: "heading".to_string(),
        }]
    );
}

#[test]
fn bundle_noop_leaves_every_list_empty() {
    let old_index = rich_old_index();
    let new_index = rich_old_index();
    let objects: BTreeMap<String, store_tree::Tree> = BTreeMap::new();
    let bundle = build_bundle(
        "greeting",
        &[],
        &old_index,
        &rich_attribution(),
        &new_index,
        &rich_attribution(),
        None,
        None,
        &objects,
    )
    .expect("the no-op bundle builds");
    assert!(bundle.prompt_changes.is_empty());
    assert!(bundle.owned_old.is_empty());
    assert!(bundle.owned_new.is_empty());
    assert!(bundle.unowned.is_empty());
}

#[test]
fn bundle_rich_labels_owned_old_owned_new_and_unowned_distinctly() {
    let bundle = bd_rich();
    let owned = OwnershipRecord {
        owner: OwnerRef {
            level: BlockLevel::SubSpan,
            atom_index: 0,
            sub_index: Some(1),
        },
        file: "greeting.rs".to_string(),
        line_start: 2,
        line_end: 2,
        note: "greet".to_string(),
    };
    assert_eq!(bundle.owned_old, vec![owned.clone()]);
    assert_eq!(bundle.owned_new, vec![owned]);
    assert_eq!(
        bundle.unowned,
        vec![CodeChange {
            change: ChangeKind::Modified,
            path: "extra.rs".to_string(),
            hash: None,
            mode: None,
            old_hash: Some(HASH_E.to_string()),
            old_mode: Some(33188),
            new_hash: Some(HASH_F.to_string()),
            new_mode: Some(33188),
        }]
    );
}

#[test]
fn extra_code_change_from_tree_projects_an_added_change() {
    let change = code_change_from_tree(&store_tree::TreeChange::Added {
        path: "sub/inner.rs".to_string(),
        hash: A.to_string(),
        mode: 33188,
    });
    assert_eq!(
        change,
        CodeChange {
            change: ChangeKind::Added,
            path: "sub/inner.rs".to_string(),
            hash: Some(A.to_string()),
            mode: Some(33188),
            old_hash: None,
            old_mode: None,
            new_hash: None,
            new_mode: None,
        }
    );
}

#[test]
fn extra_code_change_from_tree_projects_a_removed_change() {
    let change = code_change_from_tree(&store_tree::TreeChange::Removed {
        path: "gone.rs".to_string(),
        hash: C.to_string(),
        mode: 33188,
    });
    assert_eq!(
        change,
        CodeChange {
            change: ChangeKind::Removed,
            path: "gone.rs".to_string(),
            hash: Some(C.to_string()),
            mode: Some(33188),
            old_hash: None,
            old_mode: None,
            new_hash: None,
            new_mode: None,
        }
    );
}

#[test]
fn extra_validate_attribution_accepts_the_well_formed_document() {
    assert_eq!(
        validate_attribution(attribution_json()),
        Ok(rich_attribution())
    );
}
