use super::*;

const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const C: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const D: &str = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";

const SEG_DOC: &str =
    "---\nmodule: greeting\ndeps: []\n---\nGreet a person by name. Be warm.\n\nReturn the string.\n";

const SEG_PROTECTED: &str =
    "Ship v1.5 now. Edit store_hash.rs first. See e.g. tests, etc. Keep `a.b` literal. Fin.\n";

const SEG_HEADING_FENCE: &str =
    "# Title\n\nBody one. Body two.\n\n```rust\nlet x = 1.5;\n```\nTail here.\n";

const SEG_LIST: &str =
    "Intro line. Second sentence.\n\n- First item here. It continues.\n- Second item.\n\nOutro.\n";

fn bi_min() -> BlockIndex {
    BlockIndex {
        seg_version: 1,
        atoms: vec![AtomRecord {
            atom_index: 0,
            content_hash: A.to_string(),
            byte_start: 0,
            byte_end: 5,
            line_start: 1,
            line_end: 1,
        }],
        sub_spans: Vec::new(),
    }
}

fn bi_rich() -> BlockIndex {
    BlockIndex {
        seg_version: 1,
        atoms: vec![
            AtomRecord {
                atom_index: 0,
                content_hash: A.to_string(),
                byte_start: 0,
                byte_end: 10,
                line_start: 1,
                line_end: 2,
            },
            AtomRecord {
                atom_index: 1,
                content_hash: B.to_string(),
                byte_start: 10,
                byte_end: 20,
                line_start: 3,
                line_end: 3,
            },
        ],
        sub_spans: vec![
            SubSpanRecord {
                parent_atom_index: 0,
                sub_index: 0,
                content_hash: C.to_string(),
                byte_start: 0,
                byte_end: 5,
                line_start: 1,
                line_end: 1,
            },
            SubSpanRecord {
                parent_atom_index: 0,
                sub_index: 1,
                content_hash: D.to_string(),
                byte_start: 5,
                byte_end: 10,
                line_start: 1,
                line_end: 2,
            },
        ],
    }
}

fn canonical(index: &BlockIndex) -> Vec<u8> {
    store_hash::canonical_json(&serde_json::to_value(index).unwrap())
}

struct ExpectedAtom {
    atom_index: u32,
    byte_start: u32,
    byte_end: u32,
    line_start: u32,
    line_end: u32,
    text: &'static str,
}

struct ExpectedSubSpan {
    parent_atom_index: u32,
    sub_index: u32,
    byte_start: u32,
    byte_end: u32,
    line_start: u32,
    line_end: u32,
    text: &'static str,
}

fn assert_atoms(prompt: &str, index: &BlockIndex, expected: &[ExpectedAtom]) {
    assert_eq!(index.atoms.len(), expected.len());
    for (atom, want) in index.atoms.iter().zip(expected) {
        assert_eq!(atom.atom_index, want.atom_index);
        assert_eq!(atom.byte_start, want.byte_start);
        assert_eq!(atom.byte_end, want.byte_end);
        assert_eq!(atom.line_start, want.line_start);
        assert_eq!(atom.line_end, want.line_end);
        assert_eq!(
            &prompt[atom.byte_start as usize..atom.byte_end as usize],
            want.text
        );
        assert_eq!(atom.content_hash, hash::content_hash(want.text));
    }
}

fn assert_sub_spans(prompt: &str, index: &BlockIndex, expected: &[ExpectedSubSpan]) {
    assert_eq!(index.sub_spans.len(), expected.len());
    for (sub_span, want) in index.sub_spans.iter().zip(expected) {
        assert_eq!(sub_span.parent_atom_index, want.parent_atom_index);
        assert_eq!(sub_span.sub_index, want.sub_index);
        assert_eq!(sub_span.byte_start, want.byte_start);
        assert_eq!(sub_span.byte_end, want.byte_end);
        assert_eq!(sub_span.line_start, want.line_start);
        assert_eq!(sub_span.line_end, want.line_end);
        assert_eq!(
            &prompt[sub_span.byte_start as usize..sub_span.byte_end as usize],
            want.text
        );
        assert_eq!(sub_span.content_hash, hash::content_hash(want.text));
    }
}

#[test]
fn seg_version_constant_is_one() {
    assert_eq!(SEG_VERSION, 1);
}

#[test]
fn bi_min_canonicalizes_to_its_pinned_bytes() {
    assert_eq!(
        canonical(&bi_min()),
        format!(
            "{{\"atoms\":[{{\"atomIndex\":0,\"byteEnd\":5,\"byteStart\":0,\"contentHash\":\"{A}\",\"lineEnd\":1,\"lineStart\":1}}],\"segVersion\":1,\"subSpans\":[]}}\n"
        )
        .into_bytes()
    );
}

#[test]
fn bi_min_object_name_is_pinned() {
    assert_eq!(
        block_index_object_name(&bi_min()),
        "1660deacdbb4727b6f456c87b2866dfbcbd95e00bf9eda2b6936c39fcf136d28"
    );
}

#[test]
fn bi_min_envelope_is_pinned_in_full() {
    let payload = canonical(&bi_min());
    let envelope = store_hash::envelope_bytes(store_hash::ObjectKind::BlockIndex, &payload);
    let mut expected = b"napl-store block-index v1 190\n".to_vec();
    expected.extend_from_slice(&payload);
    assert_eq!(envelope, expected);
}

#[test]
fn bi_min_round_trips_through_validate() {
    let original = bi_min();
    let value = serde_json::to_value(&original).unwrap();
    assert_eq!(validate_block_index(value), Ok(original));
}

#[test]
fn bi_rich_canonicalizes_to_its_pinned_bytes() {
    assert_eq!(
        canonical(&bi_rich()),
        format!(
            "{{\"atoms\":[{{\"atomIndex\":0,\"byteEnd\":10,\"byteStart\":0,\"contentHash\":\"{A}\",\"lineEnd\":2,\"lineStart\":1}},{{\"atomIndex\":1,\"byteEnd\":20,\"byteStart\":10,\"contentHash\":\"{B}\",\"lineEnd\":3,\"lineStart\":3}}],\"segVersion\":1,\"subSpans\":[{{\"byteEnd\":5,\"byteStart\":0,\"contentHash\":\"{C}\",\"lineEnd\":1,\"lineStart\":1,\"parentAtomIndex\":0,\"subIndex\":0}},{{\"byteEnd\":10,\"byteStart\":5,\"contentHash\":\"{D}\",\"lineEnd\":2,\"lineStart\":1,\"parentAtomIndex\":0,\"subIndex\":1}}]}}\n"
        )
        .into_bytes()
    );
}

#[test]
fn bi_rich_object_name_is_pinned() {
    assert_eq!(
        block_index_object_name(&bi_rich()),
        "e9fccb1f9979d73754a520d7622fe2bcd296e7c58193a8fadfbedea12c08c902"
    );
}

#[test]
fn bi_rich_round_trips_through_validate() {
    let original = bi_rich();
    let value = serde_json::to_value(&original).unwrap();
    assert_eq!(validate_block_index(value), Ok(original));
}

#[test]
fn bi_min_verifies_through_the_store_hash_verifier() {
    let index = bi_min();
    let name = block_index_object_name(&index);
    let envelope =
        store_hash::envelope_bytes(store_hash::ObjectKind::BlockIndex, &canonical(&index));
    let verified = store_hash::verify_object(&name, &envelope).unwrap();
    assert_eq!(verified.kind, store_hash::ObjectKind::BlockIndex);
}

#[test]
fn unknown_top_level_field_is_malformed() {
    let mut value = serde_json::to_value(bi_min()).unwrap();
    value.as_object_mut().unwrap().insert("bogus".to_string(), serde_json::json!(1));
    assert!(matches!(
        validate_block_index(value),
        Err(StoreBlockError::Malformed(_))
    ));
}

#[test]
fn missing_atoms_is_malformed() {
    let mut value = serde_json::to_value(bi_min()).unwrap();
    value.as_object_mut().unwrap().remove("atoms");
    assert!(matches!(
        validate_block_index(value),
        Err(StoreBlockError::Malformed(_))
    ));
}

#[test]
fn wrong_typed_atoms_is_malformed() {
    let mut value = serde_json::to_value(bi_min()).unwrap();
    value.as_object_mut().unwrap().insert("atoms".to_string(), serde_json::json!(1));
    assert!(matches!(
        validate_block_index(value),
        Err(StoreBlockError::Malformed(_))
    ));
}

#[test]
fn unknown_atom_record_field_is_malformed() {
    let mut value = serde_json::to_value(bi_min()).unwrap();
    value["atoms"][0]
        .as_object_mut()
        .unwrap()
        .insert("bogus".to_string(), serde_json::json!(1));
    assert!(matches!(
        validate_block_index(value),
        Err(StoreBlockError::Malformed(_))
    ));
}

#[test]
fn missing_atom_content_hash_is_malformed() {
    let mut value = serde_json::to_value(bi_min()).unwrap();
    value["atoms"][0].as_object_mut().unwrap().remove("contentHash");
    assert!(matches!(
        validate_block_index(value),
        Err(StoreBlockError::Malformed(_))
    ));
}

#[test]
fn unknown_sub_span_record_field_is_malformed() {
    let mut value = serde_json::to_value(bi_rich()).unwrap();
    value["subSpans"][0]
        .as_object_mut()
        .unwrap()
        .insert("bogus".to_string(), serde_json::json!(1));
    assert!(matches!(
        validate_block_index(value),
        Err(StoreBlockError::Malformed(_))
    ));
}

#[test]
fn wrong_typed_seg_version_is_malformed() {
    let mut value = serde_json::to_value(bi_min()).unwrap();
    value["segVersion"] = serde_json::json!("1");
    assert!(matches!(
        validate_block_index(value),
        Err(StoreBlockError::Malformed(_))
    ));
}

#[test]
fn seg_version_one_past_u32_is_malformed() {
    let mut value = serde_json::to_value(bi_min()).unwrap();
    value["segVersion"] = serde_json::json!(4294967296u64);
    assert!(matches!(
        validate_block_index(value),
        Err(StoreBlockError::Malformed(_))
    ));
}

#[test]
fn largest_u32_seg_version_is_accepted() {
    let mut value = serde_json::to_value(bi_min()).unwrap();
    value["segVersion"] = serde_json::json!(4294967295u32);
    assert_eq!(validate_block_index(value).unwrap().seg_version, 4294967295);
}

#[test]
fn malformed_atom_content_hash_is_rejected() {
    let mut value = serde_json::to_value(bi_min()).unwrap();
    value["atoms"][0]["contentHash"] = serde_json::json!("xyz");
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::MalformedHash)
    );
}

#[test]
fn malformed_sub_span_content_hash_is_rejected() {
    let mut value = serde_json::to_value(bi_rich()).unwrap();
    value["subSpans"][0]["contentHash"] = serde_json::json!("xyz");
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::MalformedHash)
    );
}

#[test]
fn atom_byte_start_over_byte_end_is_an_invalid_span() {
    let mut value = serde_json::to_value(bi_min()).unwrap();
    value["atoms"][0]["byteStart"] = serde_json::json!(9);
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::InvalidSpan)
    );
}

#[test]
fn atom_line_end_under_line_start_is_an_invalid_span() {
    let mut value = serde_json::to_value(bi_min()).unwrap();
    value["atoms"][0]["lineStart"] = serde_json::json!(4);
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::InvalidSpan)
    );
}

#[test]
fn sub_span_byte_start_over_byte_end_is_an_invalid_span() {
    let mut value = serde_json::to_value(bi_rich()).unwrap();
    value["subSpans"][0]["byteStart"] = serde_json::json!(9);
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::InvalidSpan)
    );
}

#[test]
fn zero_seg_version_is_rejected() {
    let mut value = serde_json::to_value(bi_min()).unwrap();
    value["segVersion"] = serde_json::json!(0);
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::InvalidSegVersion)
    );
}

#[test]
fn sub_span_with_an_unknown_parent_atom_is_rejected() {
    let mut value = serde_json::to_value(bi_rich()).unwrap();
    value["subSpans"][0]["parentAtomIndex"] = serde_json::json!(5);
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::UnknownParentAtom)
    );
}

#[test]
fn a_duplicated_atom_index_is_non_sequential() {
    let mut value = serde_json::to_value(bi_rich()).unwrap();
    value["atoms"][1]["atomIndex"] = serde_json::json!(0);
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::NonSequentialAtomIndex)
    );
}

#[test]
fn a_skipped_atom_index_is_non_sequential() {
    let mut value = serde_json::to_value(bi_rich()).unwrap();
    value["atoms"][1]["atomIndex"] = serde_json::json!(2);
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::NonSequentialAtomIndex)
    );
}

#[test]
fn reversed_atom_records_are_non_sequential() {
    let mut value = serde_json::to_value(bi_rich()).unwrap();
    value["atoms"].as_array_mut().unwrap().reverse();
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::NonSequentialAtomIndex)
    );
}

#[test]
fn overlapping_atoms_are_not_tiled() {
    let mut value = serde_json::to_value(bi_rich()).unwrap();
    value["atoms"][1]["byteStart"] = serde_json::json!(8);
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::AtomsNotTiled)
    );
}

#[test]
fn gapped_atoms_are_not_tiled() {
    let mut value = serde_json::to_value(bi_rich()).unwrap();
    value["atoms"][1]["byteStart"] = serde_json::json!(12);
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::AtomsNotTiled)
    );
}

#[test]
fn a_first_atom_not_starting_at_zero_is_not_tiled() {
    let mut value = serde_json::to_value(bi_rich()).unwrap();
    value["atoms"][0]["byteStart"] = serde_json::json!(2);
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::AtomsNotTiled)
    );
}

#[test]
fn a_duplicated_sub_index_is_non_sequential() {
    let mut value = serde_json::to_value(bi_rich()).unwrap();
    value["subSpans"][1]["subIndex"] = serde_json::json!(0);
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::NonSequentialSubIndex)
    );
}

#[test]
fn a_skipped_sub_index_is_non_sequential() {
    let mut value = serde_json::to_value(bi_rich()).unwrap();
    value["subSpans"][1]["subIndex"] = serde_json::json!(2);
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::NonSequentialSubIndex)
    );
}

#[test]
fn a_sub_span_past_its_parent_atom_is_rejected() {
    let mut value = serde_json::to_value(bi_rich()).unwrap();
    value["subSpans"][1]["byteEnd"] = serde_json::json!(25);
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::SubSpanOutsideParent)
    );
}

#[test]
fn overlapping_sibling_sub_spans_are_not_tiled() {
    let mut value = serde_json::to_value(bi_rich()).unwrap();
    value["subSpans"][1]["byteStart"] = serde_json::json!(3);
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::SubSpansNotTiled)
    );
}

#[test]
fn gapped_sibling_sub_spans_are_not_tiled() {
    let mut value = serde_json::to_value(bi_rich()).unwrap();
    value["subSpans"][1]["byteStart"] = serde_json::json!(7);
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::SubSpansNotTiled)
    );
}

#[test]
fn a_first_sibling_not_starting_at_its_parent_atom_is_not_tiled() {
    let mut value = serde_json::to_value(bi_rich()).unwrap();
    value["subSpans"][0]["byteStart"] = serde_json::json!(2);
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::SubSpansNotTiled)
    );
}

#[test]
fn a_last_sibling_not_ending_at_its_parent_atom_is_not_tiled() {
    let mut value = serde_json::to_value(bi_rich()).unwrap();
    value["subSpans"][1]["byteEnd"] = serde_json::json!(8);
    assert_eq!(
        validate_block_index(value),
        Err(StoreBlockError::SubSpansNotTiled)
    );
}

#[test]
fn seg_doc_atoms_are_pinned() {
    let index = segment(SEG_DOC, SEG_VERSION);
    assert_atoms(
        SEG_DOC,
        &index,
        &[
            ExpectedAtom {
                atom_index: 0,
                byte_start: 0,
                byte_end: 4,
                line_start: 1,
                line_end: 1,
                text: "---\n",
            },
            ExpectedAtom {
                atom_index: 1,
                byte_start: 4,
                byte_end: 21,
                line_start: 2,
                line_end: 2,
                text: "module: greeting\n",
            },
            ExpectedAtom {
                atom_index: 2,
                byte_start: 21,
                byte_end: 30,
                line_start: 3,
                line_end: 3,
                text: "deps: []\n",
            },
            ExpectedAtom {
                atom_index: 3,
                byte_start: 30,
                byte_end: 34,
                line_start: 4,
                line_end: 4,
                text: "---\n",
            },
            ExpectedAtom {
                atom_index: 4,
                byte_start: 34,
                byte_end: 68,
                line_start: 5,
                line_end: 6,
                text: "Greet a person by name. Be warm.\n\n",
            },
            ExpectedAtom {
                atom_index: 5,
                byte_start: 68,
                byte_end: 87,
                line_start: 7,
                line_end: 7,
                text: "Return the string.\n",
            },
        ],
    );
}

#[test]
fn seg_doc_sub_spans_are_pinned() {
    let index = segment(SEG_DOC, SEG_VERSION);
    assert_sub_spans(
        SEG_DOC,
        &index,
        &[
            ExpectedSubSpan {
                parent_atom_index: 4,
                sub_index: 0,
                byte_start: 34,
                byte_end: 58,
                line_start: 5,
                line_end: 5,
                text: "Greet a person by name. ",
            },
            ExpectedSubSpan {
                parent_atom_index: 4,
                sub_index: 1,
                byte_start: 58,
                byte_end: 68,
                line_start: 5,
                line_end: 6,
                text: "Be warm.\n\n",
            },
            ExpectedSubSpan {
                parent_atom_index: 5,
                sub_index: 0,
                byte_start: 68,
                byte_end: 87,
                line_start: 7,
                line_end: 7,
                text: "Return the string.\n",
            },
        ],
    );
}

#[test]
fn seg_doc_reconstructs_exactly() {
    let index = segment(SEG_DOC, SEG_VERSION);
    assert_eq!(reconstruct(&index, SEG_DOC), SEG_DOC);
}

#[test]
fn seg_doc_object_name_is_pinned() {
    let index = segment(SEG_DOC, SEG_VERSION);
    assert_eq!(
        block_index_object_name(&index),
        "e8b2c6384b9c3e22af0d49ed99aa4a739f259f32c35035ccbd1d079990fa0e6e"
    );
}

#[test]
fn seg_doc_under_segmentation_version_two_keeps_its_spans_but_changes_its_name() {
    let one = segment(SEG_DOC, SEG_VERSION);
    let two = segment(SEG_DOC, 2);
    assert_eq!(two.seg_version, 2);
    assert_eq!(two.atoms, one.atoms);
    assert_eq!(two.sub_spans, one.sub_spans);
    assert_eq!(
        block_index_object_name(&two),
        "d7e094e7363b8eeb26302eefcaf0e6cdffda1908e296235b9312b5800e0e94e9"
    );
    assert_ne!(block_index_object_name(&two), block_index_object_name(&one));
}

#[test]
fn seg_protected_sub_spans_are_pinned() {
    let index = segment(SEG_PROTECTED, SEG_VERSION);
    assert_eq!(index.atoms.len(), 1);
    assert_sub_spans(
        SEG_PROTECTED,
        &index,
        &[
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 0,
                byte_start: 0,
                byte_end: 15,
                line_start: 1,
                line_end: 1,
                text: "Ship v1.5 now. ",
            },
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 1,
                byte_start: 15,
                byte_end: 41,
                line_start: 1,
                line_end: 1,
                text: "Edit store_hash.rs first. ",
            },
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 2,
                byte_start: 41,
                byte_end: 82,
                line_start: 1,
                line_end: 1,
                text: "See e.g. tests, etc. Keep `a.b` literal. ",
            },
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 3,
                byte_start: 82,
                byte_end: 87,
                line_start: 1,
                line_end: 1,
                text: "Fin.\n",
            },
        ],
    );
}

#[test]
fn seg_protected_reconstructs_exactly() {
    let index = segment(SEG_PROTECTED, SEG_VERSION);
    assert_eq!(reconstruct(&index, SEG_PROTECTED), SEG_PROTECTED);
}

#[test]
fn a_backticked_span_never_splits() {
    let prompt = "Call `a.b.c` now. Done.\n";
    let index = segment(prompt, SEG_VERSION);
    assert_sub_spans(
        prompt,
        &index,
        &[
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 0,
                byte_start: 0,
                byte_end: 18,
                line_start: 1,
                line_end: 1,
                text: "Call `a.b.c` now. ",
            },
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 1,
                byte_start: 18,
                byte_end: 24,
                line_start: 1,
                line_end: 1,
                text: "Done.\n",
            },
        ],
    );
}

#[test]
fn a_version_number_dot_never_splits() {
    let prompt = "Use v1.5 here. Stop.\n";
    let index = segment(prompt, SEG_VERSION);
    assert_sub_spans(
        prompt,
        &index,
        &[
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 0,
                byte_start: 0,
                byte_end: 15,
                line_start: 1,
                line_end: 1,
                text: "Use v1.5 here. ",
            },
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 1,
                byte_start: 15,
                byte_end: 21,
                line_start: 1,
                line_end: 1,
                text: "Stop.\n",
            },
        ],
    );
}

#[test]
fn a_file_path_dot_never_splits() {
    let prompt = "Edit main.rs now. Stop.\n";
    let index = segment(prompt, SEG_VERSION);
    assert_sub_spans(
        prompt,
        &index,
        &[
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 0,
                byte_start: 0,
                byte_end: 18,
                line_start: 1,
                line_end: 1,
                text: "Edit main.rs now. ",
            },
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 1,
                byte_start: 18,
                byte_end: 24,
                line_start: 1,
                line_end: 1,
                text: "Stop.\n",
            },
        ],
    );
}

#[test]
fn the_eg_initialism_never_splits() {
    let prompt = "See e.g. this. Next one.\n";
    let index = segment(prompt, SEG_VERSION);
    assert_sub_spans(
        prompt,
        &index,
        &[
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 0,
                byte_start: 0,
                byte_end: 15,
                line_start: 1,
                line_end: 1,
                text: "See e.g. this. ",
            },
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 1,
                byte_start: 15,
                byte_end: 25,
                line_start: 1,
                line_end: 1,
                text: "Next one.\n",
            },
        ],
    );
}

#[test]
fn the_ie_initialism_never_splits() {
    let prompt = "Use i.e. that. Next one.\n";
    let index = segment(prompt, SEG_VERSION);
    assert_sub_spans(
        prompt,
        &index,
        &[
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 0,
                byte_start: 0,
                byte_end: 15,
                line_start: 1,
                line_end: 1,
                text: "Use i.e. that. ",
            },
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 1,
                byte_start: 15,
                byte_end: 25,
                line_start: 1,
                line_end: 1,
                text: "Next one.\n",
            },
        ],
    );
}

#[test]
fn the_etc_abbreviation_stays_one_conservative_sub_span() {
    let prompt = "Foo, etc. bar baz.\n";
    let index = segment(prompt, SEG_VERSION);
    assert_sub_spans(
        prompt,
        &index,
        &[ExpectedSubSpan {
            parent_atom_index: 0,
            sub_index: 0,
            byte_start: 0,
            byte_end: 19,
            line_start: 1,
            line_end: 1,
            text: "Foo, etc. bar baz.\n",
        }],
    );
}

#[test]
fn a_plain_two_sentence_line_splits_at_its_terminator() {
    let prompt = "A cat sat. A dog ran.\n";
    let index = segment(prompt, SEG_VERSION);
    assert_sub_spans(
        prompt,
        &index,
        &[
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 0,
                byte_start: 0,
                byte_end: 11,
                line_start: 1,
                line_end: 1,
                text: "A cat sat. ",
            },
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 1,
                byte_start: 11,
                byte_end: 22,
                line_start: 1,
                line_end: 1,
                text: "A dog ran.\n",
            },
        ],
    );
}

#[test]
fn a_digit_opener_splits_at_its_terminator() {
    let prompt = "Item one. 2 is next.\n";
    let index = segment(prompt, SEG_VERSION);
    assert_sub_spans(
        prompt,
        &index,
        &[
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 0,
                byte_start: 0,
                byte_end: 10,
                line_start: 1,
                line_end: 1,
                text: "Item one. ",
            },
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 1,
                byte_start: 10,
                byte_end: 21,
                line_start: 1,
                line_end: 1,
                text: "2 is next.\n",
            },
        ],
    );
}

#[test]
fn seg_heading_fence_atoms_are_pinned() {
    let index = segment(SEG_HEADING_FENCE, SEG_VERSION);
    assert_atoms(
        SEG_HEADING_FENCE,
        &index,
        &[
            ExpectedAtom {
                atom_index: 0,
                byte_start: 0,
                byte_end: 9,
                line_start: 1,
                line_end: 2,
                text: "# Title\n\n",
            },
            ExpectedAtom {
                atom_index: 1,
                byte_start: 9,
                byte_end: 30,
                line_start: 3,
                line_end: 4,
                text: "Body one. Body two.\n\n",
            },
            ExpectedAtom {
                atom_index: 2,
                byte_start: 30,
                byte_end: 55,
                line_start: 5,
                line_end: 7,
                text: "```rust\nlet x = 1.5;\n```\n",
            },
            ExpectedAtom {
                atom_index: 3,
                byte_start: 55,
                byte_end: 66,
                line_start: 8,
                line_end: 8,
                text: "Tail here.\n",
            },
        ],
    );
}

#[test]
fn seg_heading_fence_sub_spans_skip_headings_and_fences() {
    let index = segment(SEG_HEADING_FENCE, SEG_VERSION);
    assert_sub_spans(
        SEG_HEADING_FENCE,
        &index,
        &[
            ExpectedSubSpan {
                parent_atom_index: 1,
                sub_index: 0,
                byte_start: 9,
                byte_end: 19,
                line_start: 3,
                line_end: 3,
                text: "Body one. ",
            },
            ExpectedSubSpan {
                parent_atom_index: 1,
                sub_index: 1,
                byte_start: 19,
                byte_end: 30,
                line_start: 3,
                line_end: 4,
                text: "Body two.\n\n",
            },
            ExpectedSubSpan {
                parent_atom_index: 3,
                sub_index: 0,
                byte_start: 55,
                byte_end: 66,
                line_start: 8,
                line_end: 8,
                text: "Tail here.\n",
            },
        ],
    );
}

#[test]
fn seg_heading_fence_reconstructs_exactly() {
    let index = segment(SEG_HEADING_FENCE, SEG_VERSION);
    assert_eq!(
        reconstruct(&index, SEG_HEADING_FENCE),
        SEG_HEADING_FENCE
    );
}

#[test]
fn seg_list_atoms_are_pinned() {
    let index = segment(SEG_LIST, SEG_VERSION);
    assert_atoms(
        SEG_LIST,
        &index,
        &[
            ExpectedAtom {
                atom_index: 0,
                byte_start: 0,
                byte_end: 30,
                line_start: 1,
                line_end: 2,
                text: "Intro line. Second sentence.\n\n",
            },
            ExpectedAtom {
                atom_index: 1,
                byte_start: 30,
                byte_end: 63,
                line_start: 3,
                line_end: 3,
                text: "- First item here. It continues.\n",
            },
            ExpectedAtom {
                atom_index: 2,
                byte_start: 63,
                byte_end: 79,
                line_start: 4,
                line_end: 5,
                text: "- Second item.\n\n",
            },
            ExpectedAtom {
                atom_index: 3,
                byte_start: 79,
                byte_end: 86,
                line_start: 6,
                line_end: 6,
                text: "Outro.\n",
            },
        ],
    );
}

#[test]
fn seg_list_sub_spans_are_pinned() {
    let index = segment(SEG_LIST, SEG_VERSION);
    assert_sub_spans(
        SEG_LIST,
        &index,
        &[
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 0,
                byte_start: 0,
                byte_end: 12,
                line_start: 1,
                line_end: 1,
                text: "Intro line. ",
            },
            ExpectedSubSpan {
                parent_atom_index: 0,
                sub_index: 1,
                byte_start: 12,
                byte_end: 30,
                line_start: 1,
                line_end: 2,
                text: "Second sentence.\n\n",
            },
            ExpectedSubSpan {
                parent_atom_index: 1,
                sub_index: 0,
                byte_start: 30,
                byte_end: 49,
                line_start: 3,
                line_end: 3,
                text: "- First item here. ",
            },
            ExpectedSubSpan {
                parent_atom_index: 1,
                sub_index: 1,
                byte_start: 49,
                byte_end: 63,
                line_start: 3,
                line_end: 3,
                text: "It continues.\n",
            },
            ExpectedSubSpan {
                parent_atom_index: 2,
                sub_index: 0,
                byte_start: 63,
                byte_end: 79,
                line_start: 4,
                line_end: 5,
                text: "- Second item.\n\n",
            },
            ExpectedSubSpan {
                parent_atom_index: 3,
                sub_index: 0,
                byte_start: 79,
                byte_end: 86,
                line_start: 6,
                line_end: 6,
                text: "Outro.\n",
            },
        ],
    );
}

#[test]
fn seg_list_reconstructs_exactly() {
    let index = segment(SEG_LIST, SEG_VERSION);
    assert_eq!(reconstruct(&index, SEG_LIST), SEG_LIST);
}

#[test]
fn an_empty_prompt_has_no_atoms_and_no_sub_spans() {
    let index = segment("", SEG_VERSION);
    assert!(index.atoms.is_empty());
    assert!(index.sub_spans.is_empty());
    assert_eq!(index.seg_version, 1);
}

#[test]
fn a_single_newline_is_one_blank_atom_with_no_sub_spans() {
    let prompt = "\n";
    let index = segment(prompt, SEG_VERSION);
    assert_atoms(
        prompt,
        &index,
        &[ExpectedAtom {
            atom_index: 0,
            byte_start: 0,
            byte_end: 1,
            line_start: 1,
            line_end: 1,
            text: "\n",
        }],
    );
    assert!(index.sub_spans.is_empty());
}

#[test]
fn an_unterminated_line_is_one_atom_and_one_conservative_sub_span() {
    let prompt = "Hello there.";
    let index = segment(prompt, SEG_VERSION);
    assert_atoms(
        prompt,
        &index,
        &[ExpectedAtom {
            atom_index: 0,
            byte_start: 0,
            byte_end: 12,
            line_start: 1,
            line_end: 1,
            text: "Hello there.",
        }],
    );
    assert_sub_spans(
        prompt,
        &index,
        &[ExpectedSubSpan {
            parent_atom_index: 0,
            sub_index: 0,
            byte_start: 0,
            byte_end: 12,
            line_start: 1,
            line_end: 1,
            text: "Hello there.",
        }],
    );
}
