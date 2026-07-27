//! `dc compile`: a pure derivation from workspace bytes to a wave-ordered artifact.
//!
//! Compile reads. It never writes to the store, never takes a lock, and never
//! persists its artifact. Two runs over the same workspace bytes and the same
//! head produce the same bytes on stdout, whatever the working directory,
//! locale, timezone, or filesystem enumeration order.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{json, Map, Value};

use crate::error::{error, OutcomeCode, Result};
use crate::hash::{json_hash, ObjectKind};
use crate::objects::{empty_module_state, module_state_hash, read_module_state, snapshot_states, ModuleState};
use crate::slice::{build_slice, input_key, CompileSlice, DepSurface};
use crate::source::{discover_sources, SourceModule};
use crate::store::{get_json, open_store, read_head, Store};
use crate::surface::SurfaceItem;
use crate::target::{builtin_target, TargetDef};
use crate::tree::flatten_tree;

/// The result of a compile: the artifact value plus the slices it contains.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileArtifact {
    pub artifact_hash: String,
    pub value: Value,
    pub slices: Vec<CompileSlice>,
}

/// Compile a workspace for one target, optionally narrowing to a single module.
pub fn compile(workspace: &Path, target_name: &str, only_module: Option<&str>) -> Result<CompileArtifact> {
    let target = builtin_target(target_name)?;
    let store = open_store(workspace);
    let head = read_head(&store)?;
    let states = match &head {
        Some(snapshot) => snapshot_states(&store, snapshot)?,
        None => BTreeMap::new(),
    };

    let sources = discover_sources(workspace)?;
    let graph = build_graph(&sources, &target)?;
    let levels = topological_levels(&graph)?;

    // Committed state and recorded surface for every module in the graph.
    let mut committed: BTreeMap<String, (ModuleState, String)> = BTreeMap::new();
    for module in graph.keys() {
        let key = (target.name.clone(), module.clone());
        let (state, state_key) = match states.get(&key) {
            Some(hash) => (read_module_state(&store, hash)?, hash.clone()),
            None => {
                let state = empty_module_state(module, &target.name)?;
                let hash = module_state_hash(&state)?;
                (state, hash)
            }
        };
        committed.insert(module.clone(), (state, state_key));
    }

    let mut input_keys: BTreeMap<String, String> = BTreeMap::new();
    let mut dep_surfaces: BTreeMap<String, Vec<DepSurface>> = BTreeMap::new();
    for (module, source) in &graph {
        let deps = collect_dep_surfaces(&store, &target, source, &committed)?;
        input_keys.insert(module.clone(), input_key(source, &target, &deps)?);
        dep_surfaces.insert(module.clone(), deps);
    }

    let frontier = changed_frontier(&graph, &committed, &input_keys, only_module)?;

    let mut slices: Vec<CompileSlice> = Vec::new();
    let present_levels: BTreeSet<usize> = frontier.iter().map(|m| levels[m]).collect();
    let wave_of: BTreeMap<usize, usize> = present_levels
        .iter()
        .enumerate()
        .map(|(index, level)| (*level, index))
        .collect();
    for module in &frontier {
        let source = &graph[module];
        let (state, state_key) = &committed[module];
        let base_files = base_output_files(&store, state)?;
        slices.push(build_slice(
            source,
            &target,
            &dep_surfaces[module],
            state,
            state_key,
            &base_files,
            wave_of[&levels[*module]],
        )?);
    }
    slices.sort_by(|a, b| (a.wave, a.module.clone()).cmp(&(b.wave, b.module.clone())));

    let mut waves: Vec<Value> = Vec::new();
    for index in 0..wave_of.len() {
        let members: Vec<Value> = slices
            .iter()
            .filter(|slice| slice.wave == index)
            .map(|slice| slice.body.clone())
            .collect();
        waves.push(json!({ "index": index as u64, "modules": members }));
    }

    let mut body = Map::new();
    body.insert("contractVersion".into(), json!(crate::CONTRACT_VERSION));
    body.insert("head".into(), json!(head));
    body.insert(
        "scope".into(),
        json!({ "module": only_module, "target": target.name }),
    );
    body.insert("waves".into(), Value::Array(waves));
    let artifact_hash = json_hash(ObjectKind::Blob, &Value::Object(body.clone()))?.0;
    body.insert("artifactHash".into(), json!(artifact_hash));

    Ok(CompileArtifact {
        artifact_hash,
        value: Value::Object(body),
        slices,
    })
}

/// Build the target-restricted dependency graph, keyed by module name.
pub fn build_graph(
    sources: &[SourceModule],
    target: &TargetDef,
) -> Result<BTreeMap<String, SourceModule>> {
    let mut graph: BTreeMap<String, SourceModule> = BTreeMap::new();
    for source in sources {
        if source.targets.iter().any(|t| t == &target.name) {
            graph.insert(source.module.clone(), source.clone());
        }
    }
    for source in graph.values() {
        for dep in &source.deps {
            if !graph.contains_key(dep) {
                return Err(error(
                    OutcomeCode::MappingIntegrity,
                    format!(
                        "module {:?} depends on {dep:?}, which does not declare target {:?}",
                        source.module, target.name
                    ),
                ));
            }
        }
    }
    Ok(graph)
}

/// Assign each module a dependency level; error on a cycle.
pub fn topological_levels(graph: &BTreeMap<String, SourceModule>) -> Result<BTreeMap<String, usize>> {
    let mut levels: BTreeMap<String, usize> = BTreeMap::new();
    let mut remaining: BTreeSet<String> = graph.keys().cloned().collect();
    while !remaining.is_empty() {
        let ready: Vec<String> = remaining
            .iter()
            .filter(|module| graph[*module].deps.iter().all(|dep| levels.contains_key(dep)))
            .cloned()
            .collect();
        if ready.is_empty() {
            let cycle: Vec<String> = remaining.iter().cloned().collect();
            return Err(error(
                OutcomeCode::MappingIntegrity,
                format!("dependency cycle among {cycle:?}"),
            ));
        }
        for module in ready {
            let level = graph[&module]
                .deps
                .iter()
                .map(|dep| levels[dep] + 1)
                .max()
                .unwrap_or(0);
            levels.insert(module.clone(), level);
            remaining.remove(&module);
        }
    }
    Ok(levels)
}

/// The changed frontier: modules whose `inputKey` moved, plus their dependents.
pub fn changed_frontier(
    graph: &BTreeMap<String, SourceModule>,
    committed: &BTreeMap<String, (ModuleState, String)>,
    input_keys: &BTreeMap<String, String>,
    only_module: Option<&str>,
) -> Result<Vec<String>> {
    if let Some(module) = only_module {
        if !graph.contains_key(module) {
            return Err(error(
                OutcomeCode::MappingIntegrity,
                format!("module {module:?} is not in the graph for this target"),
            ));
        }
        return Ok(vec![module.to_string()]);
    }
    let mut frontier: BTreeSet<String> = graph
        .keys()
        .filter(|module| {
            committed[*module].0.input_key.as_deref() != Some(input_keys[*module].as_str())
        })
        .cloned()
        .collect();
    loop {
        let grown: BTreeSet<String> = graph
            .iter()
            .filter(|(module, source)| {
                !frontier.contains(*module) && source.deps.iter().any(|dep| frontier.contains(dep))
            })
            .map(|(module, _)| module.clone())
            .collect();
        if grown.is_empty() {
            break;
        }
        frontier.extend(grown);
    }
    Ok(frontier.into_iter().collect())
}

fn collect_dep_surfaces(
    store: &Store,
    target: &TargetDef,
    source: &SourceModule,
    committed: &BTreeMap<String, (ModuleState, String)>,
) -> Result<Vec<DepSurface>> {
    let mut out: Vec<DepSurface> = Vec::new();
    for dep in &source.deps {
        let (state, _) = committed
            .get(dep)
            .ok_or_else(|| error(OutcomeCode::MappingIntegrity, format!("unknown dependency {dep:?}")))?;
        let items = read_surface_items(store, &state.surface_hash)?;
        out.push(DepSurface {
            module: dep.clone(),
            surface_hash: state.surface_hash.clone(),
            items,
        });
        let _ = target;
    }
    out.sort_by(|a, b| a.module.cmp(&b.module));
    Ok(out)
}

/// Read a recorded surface's items back out of the store.
///
/// A surface that was never published (the empty surface of an uncommitted
/// module) reads as no items rather than as an error.
pub fn read_surface_items(store: &Store, hash: &str) -> Result<Vec<SurfaceItem>> {
    if !crate::store::has_object(store, hash) {
        return Ok(Vec::new());
    }
    let value = get_json(store, hash, ObjectKind::Surface)?;
    let entries = value["items"].as_array().cloned().unwrap_or_default();
    let mut items: Vec<SurfaceItem> = entries
        .iter()
        .map(|item| SurfaceItem {
            path: item["path"].as_str().unwrap_or_default().to_string(),
            kind: item["kind"].as_str().unwrap_or_default().to_string(),
            signature: item["signature"].as_str().unwrap_or_default().to_string(),
        })
        .collect();
    items.sort();
    Ok(items)
}

/// The committed owned-output manifest of a module, as `(path, blob)` pairs.
pub fn base_output_files(store: &Store, state: &ModuleState) -> Result<Vec<(String, String)>> {
    if !crate::store::has_object(store, &state.output_tree) {
        return Ok(Vec::new());
    }
    let mut read = |hash: &str| get_json(store, hash, ObjectKind::Tree);
    let flat = flatten_tree(&state.output_tree, &mut read)?;
    Ok(flat.into_iter().collect())
}
