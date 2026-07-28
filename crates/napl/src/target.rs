//! Target definitions: placement, owned outputs, surface grammar, projections.
//!
//! A target definition is itself a content-addressed object, and its hash enters
//! every `inputKey`. Changing where a module is placed, or what it is allowed to
//! own, therefore invalidates every outstanding receipt rather than silently
//! reinterpreting one.

use napl_store::store_hash::ObjectKind;
use serde_json::{json, Value};

use crate::canon::json_hash;
use crate::error::{error, OutcomeCode, Result};
use crate::paths::is_under;
use crate::source::SourceModule;

/// A built-in target definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetDef {
    pub name: String,
    pub entry_point_version: u32,
    pub manifest_file: String,
    pub source_dir: String,
    pub source_extension: String,
    /// The snapshot-wide derived view this target projects at the workspace root.
    pub projection_path: String,
}

/// The names of every built-in target, sorted.
pub fn builtin_target_names() -> Vec<String> {
    vec!["rust".to_string(), "typescript".to_string()]
}

/// Look up a built-in target definition by name.
pub fn builtin_target(name: &str) -> Result<TargetDef> {
    match name {
        "rust" => Ok(TargetDef {
            name: "rust".into(),
            entry_point_version: 1,
            manifest_file: "Cargo.toml".into(),
            source_dir: "src".into(),
            source_extension: "rs".into(),
            projection_path: "Cargo.toml".into(),
        }),
        "typescript" => Ok(TargetDef {
            name: "typescript".into(),
            entry_point_version: 1,
            manifest_file: "package.json".into(),
            source_dir: "src".into(),
            source_extension: "ts".into(),
            projection_path: "package.json".into(),
        }),
        other => Err(error(
            OutcomeCode::UnsupportedVersion,
            format!(
                "unknown target {other:?}; known targets: {:?}",
                builtin_target_names()
            ),
        )),
    }
}

/// The install root a module occupies: the crate directory its prompt sits in.
///
/// The crate is the folder. A module's `.napl` prompt lives inside the crate
/// directory that receives its code, so the placement root is that prompt's
/// parent directory, workspace-relative. Several prompts sharing one directory
/// therefore share one crate.
pub fn placement_root(source: &SourceModule) -> String {
    match source.path.rsplit_once('/') {
        Some((dir, _)) => dir.to_string(),
        None => String::new(),
    }
}

/// The owned-output constraint for a crate: the manifest plus the source tree.
pub fn owned_globs(target: &TargetDef, root: &str) -> Vec<String> {
    vec![
        format!("{root}/{}", target.manifest_file),
        format!("{root}/{}/**", target.source_dir),
    ]
}

/// True when `path` is an output a crate rooted at `root` may own.
///
/// The crate's shared entry files are derived projections owned by no module, so
/// they are never ownable even though they sit under the source tree.
pub fn is_owned_path(target: &TargetDef, root: &str, path: &str) -> bool {
    if projection_owned_paths(target, root).iter().any(|p| p == path) {
        return false;
    }
    let src = format!("{root}/{}", target.source_dir);
    path == format!("{root}/{}", target.manifest_file) || (is_under(path, &src) && path != src)
}

/// The crate-local paths that are derived projections rather than owned outputs.
///
/// The crate root `lib.rs` is recomputed at commit from the union of the crate's
/// committed module file sets, so no module ever owns it and a candidate that
/// writes it is rejected. The crate manifest is deliberately not here: it stays
/// owned and shared, guarded by a byte-identity check rather than derivation.
pub fn projection_owned_paths(target: &TargetDef, root: &str) -> Vec<String> {
    match target.name.as_str() {
        "rust" => vec![format!("{root}/{}/lib.rs", target.source_dir)],
        _ => Vec::new(),
    }
}

/// The stem a source file contributes to the crate root module list: its first
/// path segment under `src/`, with a `.rs` file suffix removed. A nested file
/// such as `store_blocks/mod.rs` contributes its top segment `store_blocks`.
fn module_list_stem(target: &TargetDef, root: &str, path: &str) -> Option<String> {
    let src_prefix = format!("{root}/{}/", target.source_dir);
    let rest = path.strip_prefix(&src_prefix)?;
    let ext = format!(".{}", target.source_extension);
    if !rest.ends_with(&ext) {
        return None;
    }
    let segment = rest.split('/').next().unwrap_or(rest);
    let stem = segment.strip_suffix(&ext).unwrap_or(segment);
    if stem.is_empty() || stem == "lib" || stem == "main" {
        return None;
    }
    Some(stem.to_string())
}

/// Recompute a crate root `lib.rs` from its committed module file sets.
///
/// The body is a sorted `pub mod` list over every distinct source stem the
/// crate's modules install, followed, only when at least one module exposes a
/// command table, by a registry aggregator the dispatch loop iterates. It is a
/// pure function of the sorted inputs, so it derives byte-identically regardless
/// of the order the modules landed.
pub fn derive_lib_projection(
    target: &TargetDef,
    root: &str,
    file_paths: &[String],
    command_providers: &[String],
) -> (String, Vec<u8>) {
    let mut stems: Vec<String> = file_paths
        .iter()
        .filter_map(|path| module_list_stem(target, root, path))
        .collect();
    stems.sort();
    stems.dedup();
    let mut providers: Vec<String> = command_providers.to_vec();
    providers.sort();
    providers.dedup();

    let mut out = String::new();
    for stem in &stems {
        out.push_str("pub mod ");
        out.push_str(stem);
        out.push_str(";\n");
    }
    if !providers.is_empty() {
        out.push('\n');
        out.push_str("pub fn registry() -> Vec<crate::cli::CommandSpec> {\n");
        out.push_str("    let mut specs: Vec<crate::cli::CommandSpec> = Vec::new();\n");
        for provider in &providers {
            out.push_str("    specs.extend_from_slice(crate::");
            out.push_str(provider);
            out.push_str("::commands());\n");
        }
        out.push_str("    specs\n");
        out.push_str("}\n");
    }
    (
        format!("{root}/{}/lib.rs", target.source_dir),
        out.into_bytes(),
    )
}

/// The surface grammar that makes extraction sound by construction.
pub fn surface_grammar(target: &TargetDef) -> Value {
    match target.name.as_str() {
        "rust" => json!({
            "globReexports": "rejected",
            "language": "rust",
            "macroGeneratedPublicItems": "rejected",
            "namedReexports": "recorded as the unresolved written binding",
            "parseErrors": "reject the candidate",
            "publicItems": "named pub declarations at statically visible paths",
        }),
        _ => json!({
            "defaultExports": "rejected",
            "inferredPublicTypes": "rejected",
            "language": "typescript",
            "parseErrors": "reject the candidate",
            "publicItems": "explicit named exports only",
            "starExports": "rejected",
        }),
    }
}

/// The canonical JSON body of a target definition object.
pub fn target_def_json(target: &TargetDef) -> Value {
    json!({
        "contractVersion": crate::version::CONTRACT_VERSION,
        "entryPointVersion": target.entry_point_version,
        "manifestFile": target.manifest_file,
        "name": target.name,
        "ownedGlobs": ["<crate>/{manifest}", "<crate>/{sourceDir}/**"],
        "placement": "<crate>/",
        "projectionPath": target.projection_path,
        "sourceDir": target.source_dir,
        "sourceExtension": target.source_extension,
        "surfaceGrammar": surface_grammar(target),
    })
}

/// The content identity of a target definition.
pub fn target_def_hash(target: &TargetDef) -> String {
    json_hash(ObjectKind::TargetDef, &target_def_json(target))
}

/// The placement facts that enter a module's `inputKey`.
pub fn placement_facts(target: &TargetDef, root: &str) -> Value {
    json!({
        "ownedGlobs": owned_globs(target, root),
        "root": root,
    })
}

/// Recompute the shared workspace projection from a committed member set.
///
/// This is a derived projection: it is never conflict-bearing, and it is always
/// rebuilt from the winning merged head rather than carried across a rebase. It
/// is a pure function of the sorted member set, so two concurrent commits that
/// land in either order derive byte-identical manifests.
pub fn derive_projection(target: &TargetDef, members: &[String]) -> (String, Vec<u8>) {
    let mut sorted: Vec<String> = members.to_vec();
    sorted.sort();
    sorted.dedup();
    let bytes = match target.name.as_str() {
        "rust" => {
            let mut out = String::from("[workspace]\nresolver = \"2\"\nmembers = [\n");
            for member in &sorted {
                out.push_str(&format!("    \"{member}\",\n"));
            }
            out.push_str("]\n");
            out.into_bytes()
        }
        _ => crate::canon::canonical_bytes(&json!({
            "private": true,
            "workspaces": sorted,
        })),
    };
    (target.projection_path.clone(), bytes)
}
