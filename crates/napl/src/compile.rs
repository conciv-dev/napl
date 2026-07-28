//! `napl compile`: a pure derivation from workspace bytes to a wave-ordered
//! artifact.
//!
//! Compile reads. It never writes to the store, never takes a lock, and never
//! persists its artifact. Two runs over the same source bytes and the same head
//! produce the same bytes, whatever the working directory, locale, timezone, or
//! filesystem enumeration order — none of which this function can even observe,
//! because everything it uses arrives as an argument.

use std::collections::BTreeMap;

use napl_store::store_hash::ObjectKind;
use serde_json::{json, Map, Value};

use crate::canon::json_hash;
use crate::error::{error, OutcomeCode, Result};
use crate::graph::{build_graph, changed_frontier, topological_levels, Graph};
use crate::objects::{
    empty_module_state, module_state_hash, read_module_state, snapshot_states, ModuleState,
};
use crate::slice::{build_slice, input_key, CompileSlice, DepSurface};
use crate::source::SourceModule;
use crate::store_view::{flatten_tree, get_json, has_object, ObjectSource};
use crate::surface::{surface_items_from_json, SurfaceItem};
use crate::target::{builtin_target, TargetDef};
use crate::trees::{empty_tree_hash, tree_of};

/// The result of a compile: the artifact value plus the slices it contains.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileArtifact {
    pub artifact_hash: String,
    pub value: Value,
    pub slices: Vec<CompileSlice>,
}

/// Compile a source set for one target, optionally narrowing to one module.
pub fn compile(
    source: &dyn ObjectSource,
    sources: &[SourceModule],
    target_name: &str,
    only_module: Option<&str>,
) -> Result<CompileArtifact> {
    let target = builtin_target(target_name)?;
    let head = source.head()?;
    let states = head_states(source, head.as_deref())?;

    let graph = build_graph(sources, &target)?;
    let levels = topological_levels(&graph)?;

    let mut committed: BTreeMap<String, (ModuleState, String)> = BTreeMap::new();
    for module in graph.keys() {
        committed.insert(module.clone(), state_of(source, &states, &target, module)?);
    }

    let mut input_keys: BTreeMap<String, String> = BTreeMap::new();
    let mut dep_surfaces: BTreeMap<String, Vec<DepSurface>> = BTreeMap::new();
    for (module, declared) in &graph {
        let deps = collect_dep_surfaces(source, declared, &committed)?;
        input_keys.insert(module.clone(), input_key(declared, &target, &deps));
        dep_surfaces.insert(module.clone(), deps);
    }

    let committed_keys: BTreeMap<String, Option<String>> = committed
        .iter()
        .map(|(module, (state, _))| (module.clone(), state.input_key.clone()))
        .collect();
    let frontier = changed_frontier(&graph, &committed_keys, &input_keys, only_module)?;

    let present_levels: std::collections::BTreeSet<usize> =
        frontier.iter().map(|m| levels[m]).collect();
    let wave_of: BTreeMap<usize, usize> = present_levels
        .iter()
        .enumerate()
        .map(|(index, level)| (*level, index))
        .collect();

    let mut slices: Vec<CompileSlice> = Vec::new();
    for module in &frontier {
        let declared = &graph[module];
        let (state, state_key) = &committed[module];
        let base_files = base_output_files(source, state)?;
        slices.push(build_slice(
            declared,
            &target,
            &dep_surfaces[module],
            state,
            state_key,
            &base_files,
            wave_of[&levels[module]],
        ));
    }
    slices.sort_by(|a, b| (a.wave, a.module.clone()).cmp(&(b.wave, b.module.clone())));

    let waves: Vec<Value> = (0..wave_of.len())
        .map(|index| {
            let members: Vec<Value> = slices
                .iter()
                .filter(|slice| slice.wave == index)
                .map(|slice| slice.body.clone())
                .collect();
            json!({ "index": index as u64, "modules": members })
        })
        .collect();

    let mut body = Map::new();
    body.insert("contractVersion".into(), json!(crate::version::CONTRACT_VERSION));
    body.insert("head".into(), json!(head));
    body.insert(
        "scope".into(),
        json!({ "module": only_module, "target": target.name }),
    );
    body.insert("waves".into(), Value::Array(waves));
    let artifact_hash = json_hash(ObjectKind::Blob, &Value::Object(body.clone()));
    body.insert("artifactHash".into(), json!(artifact_hash));

    Ok(CompileArtifact {
        artifact_hash,
        value: Value::Object(body),
        slices,
    })
}

/// Compute one module's slice as of a given store snapshot.
///
/// Commit uses this to re-derive a receipt's identities at the bases the receipt
/// claims, and again at the current head, without either evaluation being able
/// to borrow the other's assumptions.
pub fn slice_at(
    source: &dyn ObjectSource,
    sources: &[SourceModule],
    target_name: &str,
    module: &str,
    snapshot: Option<&str>,
) -> Result<CompileSlice> {
    let target = builtin_target(target_name)?;
    let states = head_states(source, snapshot)?;
    let graph = build_graph(sources, &target)?;
    topological_levels(&graph)?;
    let declared = graph.get(module).ok_or_else(|| {
        error(
            OutcomeCode::MappingIntegrity,
            format!("module {module:?} is not in the graph for target {target_name:?}"),
        )
    })?;

    let mut committed: BTreeMap<String, (ModuleState, String)> = BTreeMap::new();
    for name in std::iter::once(module.to_string()).chain(declared.deps.iter().cloned()) {
        let entry = state_of(source, &states, &target, &name)?;
        committed.insert(name, entry);
    }

    let deps = collect_dep_surfaces(source, declared, &committed)?;
    let (state, state_key) = &committed[module];
    let base_files = base_output_files(source, state)?;
    Ok(build_slice(
        declared, &target, &deps, state, state_key, &base_files, 0,
    ))
}

/// The state table of a snapshot, empty when there is no snapshot.
pub fn head_states(
    source: &dyn ObjectSource,
    snapshot: Option<&str>,
) -> Result<BTreeMap<(String, String), String>> {
    match snapshot {
        Some(hash) => snapshot_states(source, hash),
        None => Ok(BTreeMap::new()),
    }
}

/// The committed state of one module, or the empty state when it has none.
pub fn state_of(
    source: &dyn ObjectSource,
    states: &BTreeMap<(String, String), String>,
    target: &TargetDef,
    module: &str,
) -> Result<(ModuleState, String)> {
    match states.get(&(target.name.clone(), module.to_string())) {
        Some(hash) => Ok((read_module_state(source, hash)?, hash.clone())),
        None => {
            let state = empty_module_state(module, &target.name, &empty_tree_hash());
            let hash = module_state_hash(&state);
            Ok((state, hash))
        }
    }
}

/// The content identity of a source set: the tree over normalized source hashes.
///
/// Recorded in receipts as provenance about which source tree the work was
/// generated from. It is not a commit precondition: the per-module `inputKey` is
/// the precondition, and it is narrower.
pub fn workspace_source_hash(sources: &[SourceModule]) -> Result<String> {
    let entries: BTreeMap<String, String> = sources
        .iter()
        .map(|s| (s.path.clone(), s.normalized_source_hash.clone()))
        .collect();
    Ok(tree_of(&entries)?.root)
}

/// Read a recorded surface's items back out of the store.
///
/// A surface that was never published — the empty surface of an uncommitted
/// module — reads as no items rather than as an error.
pub fn read_surface_items(source: &dyn ObjectSource, hash: &str) -> Result<Vec<SurfaceItem>> {
    if !has_object(source, hash) {
        return Ok(Vec::new());
    }
    Ok(surface_items_from_json(&get_json(
        source,
        hash,
        ObjectKind::Surface,
    )?))
}

/// The committed owned-output manifest of a module, as `(path, blob)` pairs.
pub fn base_output_files(
    source: &dyn ObjectSource,
    state: &ModuleState,
) -> Result<Vec<(String, String)>> {
    if !has_object(source, &state.output_tree) {
        return Ok(Vec::new());
    }
    Ok(flatten_tree(source, &state.output_tree)?
        .into_iter()
        .map(|(path, (hash, _mode))| (path, hash))
        .collect())
}

fn collect_dep_surfaces(
    source: &dyn ObjectSource,
    declared: &SourceModule,
    committed: &BTreeMap<String, (ModuleState, String)>,
) -> Result<Vec<DepSurface>> {
    let mut out: Vec<DepSurface> = Vec::new();
    for dep in &declared.deps {
        let (state, _) = committed.get(dep).ok_or_else(|| {
            error(
                OutcomeCode::MappingIntegrity,
                format!("unknown dependency {dep:?}"),
            )
        })?;
        out.push(DepSurface {
            module: dep.clone(),
            surface_hash: state.surface_hash.clone(),
            items: read_surface_items(source, &state.surface_hash)?,
        });
    }
    out.sort_by(|a, b| a.module.cmp(&b.module));
    Ok(out)
}

/// The graph a target restricts a source set to, for callers that need it
/// without compiling.
pub fn graph_for(sources: &[SourceModule], target_name: &str) -> Result<Graph> {
    build_graph(sources, &builtin_target(target_name)?)
}
