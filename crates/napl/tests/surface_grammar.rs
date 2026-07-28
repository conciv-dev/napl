//! The surface grammar: what extraction records, and what it refuses.

mod pure;

use pure::rust_candidate;
use napl::candidate::{ingest, default_limits, EntryKind, ScannedEntry};
use napl::error::OutcomeCode;
use napl::surface::{extract_surface, surface_hash, surface_json, SurfaceItem};
use napl::target::builtin_target;

fn extract(lib: &str) -> Result<Vec<SurfaceItem>, napl::error::CompilerError> {
    let target = builtin_target("rust").unwrap();
    let candidate = rust_candidate("base", lib);
    extract_surface(&target, "crates/base", &candidate.files)
}

fn typescript(index: &str) -> Result<Vec<SurfaceItem>, napl::error::CompilerError> {
    let target = builtin_target("typescript").unwrap();
    let entries = vec![
        ScannedEntry {
            path: "crates/base/package.json".to_string(),
            kind: EntryKind::File,
            bytes: b"{}".to_vec(),
        },
        ScannedEntry {
            path: "crates/base/src/index.ts".to_string(),
            kind: EntryKind::File,
            bytes: index.as_bytes().to_vec(),
        },
    ];
    let candidate = ingest(&entries, default_limits()).unwrap();
    extract_surface(&target, "crates/base", &candidate.files)
}

#[test]
fn a_public_function_is_recorded_with_its_signature() {
    let items = extract("pub fn greet(name: &str) -> String { name.into() }\n").unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].path, "greet");
    assert_eq!(items[0].kind, "fn");
    assert_eq!(items[0].signature, "pub fn greet ( name : & str ) -> String");
}

#[test]
fn a_private_item_is_not_part_of_the_surface() {
    let items = extract("fn hidden() {}\npub fn shown() {}\n").unwrap();
    assert_eq!(
        items.iter().map(|i| i.path.as_str()).collect::<Vec<&str>>(),
        vec!["shown"]
    );
}

#[test]
fn a_private_body_change_leaves_the_surface_hash_untouched() {
    let before = extract("pub fn greet() -> u32 { 1 }\n").unwrap();
    let after = extract("pub fn greet() -> u32 { 2 + 2 }\n").unwrap();
    assert_eq!(
        surface_hash("base", "rust", &before),
        surface_hash("base", "rust", &after)
    );
}

#[test]
fn reformatting_a_signature_leaves_the_surface_hash_untouched() {
    let before = extract("pub fn greet(name: &str) -> String { name.into() }\n").unwrap();
    let after = extract("/// docs\npub fn greet(\n  name: &str,\n) -> String { name.into() }\n")
        .unwrap();
    assert_eq!(
        surface_hash("base", "rust", &before),
        surface_hash("base", "rust", &after)
    );
}

#[test]
fn a_glob_reexport_is_rejected_as_mapping_integrity() {
    let error = extract("mod inner;\npub use inner::*;\n").unwrap_err();
    assert_eq!(error.code, OutcomeCode::MappingIntegrity);
    assert!(error.detail.contains("glob re-export"));
}

#[test]
fn a_named_pub_use_is_recorded_as_the_written_binding() {
    let items = extract("mod inner;\npub use inner::Widget;\n").unwrap();
    let entry = items.iter().find(|i| i.path == "Widget").unwrap();
    assert_eq!(entry.kind, "use");
    // The written binding, unresolved: no signature of the underlying item.
    assert_eq!(entry.signature, "pub use inner :: Widget ;");
    assert!(!entry.signature.contains("struct"));
    assert!(!entry.signature.contains("fn"));
}

#[test]
fn a_macro_that_emits_pub_items_is_rejected() {
    let error = extract("macro_rules! expose { () => { pub fn sneaky() {} } }\n").unwrap_err();
    assert_eq!(error.code, OutcomeCode::MappingIntegrity);
    assert!(error.detail.contains("macro_rules!"));
}

#[test]
fn a_parse_error_rejects_the_candidate() {
    let error = extract("pub fn broken( {\n").unwrap_err();
    assert_eq!(error.code, OutcomeCode::MappingIntegrity);
}

#[test]
fn items_behind_a_private_module_are_not_publicly_visible() {
    let target = builtin_target("rust").unwrap();
    let candidate = pure::entries_candidate(&[
        (
            "crates/base/Cargo.toml".to_string(),
            "[package]\nname = \"base\"\n".to_string(),
        ),
        (
            "crates/base/src/lib.rs".to_string(),
            "mod hidden;\npub mod shown;\n".to_string(),
        ),
        (
            "crates/base/src/hidden.rs".to_string(),
            "pub fn invisible() {}\n".to_string(),
        ),
        (
            "crates/base/src/shown.rs".to_string(),
            "pub fn visible() {}\n".to_string(),
        ),
    ]);
    let items = extract_surface(&target, "crates/base", &candidate.files).unwrap();
    let paths: Vec<&str> = items.iter().map(|i| i.path.as_str()).collect();
    assert!(paths.contains(&"shown::visible"));
    assert!(!paths.iter().any(|p| p.contains("invisible")));
}

#[test]
fn extraction_is_reproducible_byte_for_byte() {
    let lib = "pub struct Widget { pub id: u32 }\npub fn make() -> Widget { Widget { id: 0 } }\n";
    let first = extract(lib).unwrap();
    let second = extract(lib).unwrap();
    assert_eq!(first, second);
    assert_eq!(
        napl::canon::canonical_bytes(&surface_json("base", "rust", &first)),
        napl::canon::canonical_bytes(&surface_json("base", "rust", &second))
    );
}

#[test]
fn a_typescript_named_export_is_recorded() {
    let items = typescript("export function greet(name: string): string { return name; }\n").unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].path, "index::greet");
    assert_eq!(items[0].kind, "function");
}

#[test]
fn a_typescript_star_export_is_rejected() {
    let error = typescript("export * from \"./other\";\n").unwrap_err();
    assert_eq!(error.code, OutcomeCode::MappingIntegrity);
    assert!(error.detail.contains("export *"));
}

#[test]
fn a_typescript_default_export_is_rejected() {
    let error = typescript("export default 42;\n").unwrap_err();
    assert_eq!(error.code, OutcomeCode::MappingIntegrity);
    assert!(error.detail.contains("default export"));
}

#[test]
fn a_typescript_inferred_export_type_is_rejected() {
    let error = typescript("export const answer = 42;\n").unwrap_err();
    assert_eq!(error.code, OutcomeCode::MappingIntegrity);
    assert!(error.detail.contains("inferred"));
}

#[test]
fn the_empty_surface_has_a_stable_identity() {
    assert_eq!(
        napl::surface::empty_surface_hash("base", "rust"),
        surface_hash("base", "rust", &[])
    );
    assert_ne!(
        napl::surface::empty_surface_hash("base", "rust"),
        napl::surface::empty_surface_hash("other", "rust")
    );
}
