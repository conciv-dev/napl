//! Per-module compile slices and the derived keys that pin them.
//!
//! A slice is everything a producer needs and nothing it does not. There is no
//! provider, model, prompt assembly, credential, timestamp, retry policy, price,
//! or test result anywhere in this file — those live outside the compiler by
//! construction, not by convention.

use serde_json::{json, Map, Value};

use crate::error::Result;
use crate::hash::{json_hash, ObjectKind};
use crate::objects::ModuleState;
use crate::source::SourceModule;
use crate::surface::{surface_json, SurfaceItem};
use crate::target::{owned_globs, placement_facts, placement_root, surface_grammar, target_def_hash, TargetDef};

/// A dependency's recorded surface as it enters a slice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepSurface {
    pub module: String,
    pub surface_hash: String,
    pub items: Vec<SurfaceItem>,
}

/// One module's compile slice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileSlice {
    pub module: String,
    pub target: String,
    pub input_key: String,
    pub base_state_key: String,
    pub slice_hash: String,
    pub wave: usize,
    pub body: Value,
}

/// The closure manifest whose hash is the module's `inputKey`.
///
/// It names the normalized source, every direct dependency's *recorded* surface
/// hash, the placement facts, the entry-point version, the target and its
/// definition hash, and the contract version. Nothing else can move it.
pub fn closure_manifest(
    source: &SourceModule,
    target: &TargetDef,
    deps: &[DepSurface],
) -> Result<Value> {
    let encoded: Vec<Value> = deps
        .iter()
        .map(|dep| json!({ "module": dep.module, "surfaceHash": dep.surface_hash }))
        .collect();
    Ok(json!({
        "contractVersion": crate::CONTRACT_VERSION,
        "deps": encoded,
        "entryPointVersion": target.entry_point_version,
        "normalizedSourceHash": source.normalized_source_hash,
        "placement": placement_facts(target, &source.module),
        "target": target.name,
        "targetDefHash": target_def_hash(target)?,
    }))
}

/// Compute a module's `inputKey`.
pub fn input_key(source: &SourceModule, target: &TargetDef, deps: &[DepSurface]) -> Result<String> {
    json_hash(ObjectKind::Blob, &closure_manifest(source, target, deps)?).map(|(hash, _)| hash)
}

/// What a receipt must carry, and what it may optionally report.
pub fn receipt_requirements() -> Value {
    json!({
        "optionalReported": ["gates", "notes", "producer", "usage"],
        "receiptVersion": crate::receipt::RECEIPT_VERSION,
        "required": [
            "baseStateKey",
            "baseStoreSnapshot",
            "baseWorkspaceHash",
            "candidateTreeHash",
            "inputKey",
            "module",
            "outputManifest",
            "receiptVersion",
            "sliceHash",
            "target",
        ],
    })
}

/// Build a module's compile slice.
pub fn build_slice(
    source: &SourceModule,
    target: &TargetDef,
    deps: &[DepSurface],
    base: &ModuleState,
    base_state_key: &str,
    base_files: &[(String, String)],
    wave: usize,
) -> Result<CompileSlice> {
    let input_key = input_key(source, target, deps)?;
    let dependencies: Vec<Value> = deps
        .iter()
        .map(|dep| {
            json!({
                "module": dep.module,
                "surface": surface_json(&dep.module, &target.name, &dep.items),
                "surfaceHash": dep.surface_hash,
            })
        })
        .collect();
    let base_manifest: Vec<Value> = base_files
        .iter()
        .map(|(path, hash)| json!({ "hash": hash, "path": path }))
        .collect();

    let mut body = Map::new();
    body.insert(
        "allowedOutputs".into(),
        json!({
            "ownedGlobs": owned_globs(target, &source.module),
            "root": placement_root(target, &source.module),
            "surfaceGrammar": surface_grammar(target),
        }),
    );
    body.insert(
        "baseOutput".into(),
        json!({
            "baseStateKey": base_state_key,
            "files": base_manifest,
            "outputTree": base.output_tree,
            "surfaceHash": base.surface_hash,
        }),
    );
    body.insert("contractVersion".into(), json!(crate::CONTRACT_VERSION));
    body.insert("dependencies".into(), Value::Array(dependencies));
    body.insert("inputKey".into(), json!(input_key));
    body.insert("module".into(), json!(source.module));
    body.insert("normalizedSource".into(), json!(source.normalized_body));
    body.insert(
        "normalizedSourceHash".into(),
        json!(source.normalized_source_hash),
    );
    body.insert("receiptRequirements".into(), receipt_requirements());
    body.insert("target".into(), json!(target.name));
    body.insert("tests".into(), json!(source.tests));

    let slice_hash = json_hash(ObjectKind::Blob, &Value::Object(body.clone()))?.0;
    body.insert("sliceHash".into(), json!(slice_hash));
    body.insert("wave".into(), json!(wave as u64));

    Ok(CompileSlice {
        module: source.module.clone(),
        target: target.name.clone(),
        input_key,
        base_state_key: base_state_key.to_string(),
        slice_hash,
        wave,
        body: Value::Object(body),
    })
}

/// Recompute a slice's hash from its own body.
///
/// `sliceHash` and `wave` are excluded: the hash must identify the compile work,
/// not the position that work happens to occupy in one particular sweep.
pub fn recompute_slice_hash(body: &Value) -> Result<String> {
    let mut stripped = body.as_object().cloned().unwrap_or_default();
    stripped.remove("sliceHash");
    stripped.remove("wave");
    json_hash(ObjectKind::Blob, &Value::Object(stripped)).map(|(hash, _)| hash)
}
