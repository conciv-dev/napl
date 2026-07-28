use std::collections::BTreeMap;
use std::path::Path;

use crate::authoring::draft_receipt;
use crate::commit::{commit, CommitReport};
use crate::compile::base_output_files;
use crate::disk;
use crate::error::{error, error_payload, OutcomeCode, Result};
use crate::porcelain::committed_state;
use crate::source::SourceModule;
use crate::store_view::get_blob;
use crate::target::{builtin_target, placement_root, TargetDef};
use crate::workspace::{discover_sources, write_file};

/// Relocate a module's installed files to a new placement through the guarded
/// commit path, re-verifying at the destination. Nothing installs unless the
/// commit succeeds.
pub fn relocate_module(
    workspace: &Path,
    target_name: &str,
    module: &str,
    dest: &str,
) -> CommitReport {
    match prepare(workspace, target_name, module, dest) {
        Ok(plan) => commit(
            workspace,
            &plan.receipt_path,
            &plan.staging,
            plan.attribution_path.as_deref(),
            plan.no_verify,
        ),
        Err(err) => CommitReport {
            outcome: err.code,
            payload: error_payload(&err, false, false),
        },
    }
}

/// The staged relocation ready for the guarded commit, including the attribution
/// carried forward with its path prefixes recomputed against the destination.
struct RelocationPlan {
    staging: std::path::PathBuf,
    receipt_path: std::path::PathBuf,
    attribution_path: Option<std::path::PathBuf>,
    no_verify: bool,
}

fn prepare(
    workspace: &Path,
    target_name: &str,
    module: &str,
    dest: &str,
) -> Result<RelocationPlan> {
    let target = builtin_target(target_name)?;
    let sources = discover_sources(workspace)?;
    let source = sources
        .iter()
        .find(|source| source.module == module)
        .ok_or_else(|| {
            error(
                OutcomeCode::MappingIntegrity,
                format!("module {module:?} has no prompt file in the workspace"),
            )
        })?;
    let canonical = placement_root(source);
    if dest != canonical {
        return Err(error(
            OutcomeCode::InvalidCandidate,
            format!(
                "destination {dest:?} does not match {module:?}'s prompt directory {canonical:?}; move the prompt into the destination crate first"
            ),
        ));
    }

    let store = disk::open(workspace);
    let state = committed_state(&store, target_name, module)?.ok_or_else(|| {
        error(
            OutcomeCode::MappingIntegrity,
            format!("module {module:?} has no committed output to relocate"),
        )
    })?;
    let blobs = base_output_files(&store, &state)?;
    if blobs.is_empty() {
        return Err(error(
            OutcomeCode::MappingIntegrity,
            format!("module {module:?} has no committed output to relocate"),
        ));
    }
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for (path, blob) in &blobs {
        files.insert(path.clone(), get_blob(&store, blob)?);
    }

    let old_root = derive_old_root(&files, &target)?;
    let placements = module_placements(&sources);
    let relocated = relocate_files(&files, &old_root, dest, &target, &placements)?;

    let staging = store.root.join("tmp").join(format!("mv-{module}"));
    if staging.exists() {
        std::fs::remove_dir_all(&staging).map_err(|e| disk::io(&staging, &e))?;
    }
    for (path, bytes) in &relocated {
        write_file(&staging.join(path), bytes)?;
    }

    let receipt = draft_receipt(workspace, target_name, module, &staging, None)?;
    let receipt_path = store.root.join("tmp").join(format!("mv-{module}.json"));
    write_file(&receipt_path, &crate::canon::canonical_bytes(&receipt))?;

    // A relocation recomputes only the path prefix of a mapping, never its line
    // content: the committed attribution rides along with each file re-rooted
    // from the old placement to the destination. A module that never attributed
    // has nothing to carry, so the relocation rides the escape hatch.
    let (attribution_path, no_verify) =
        match crate::porcelain::committed_attribution_yaml(&store, target_name, module)? {
            Some(bytes) => {
                let text = String::from_utf8(bytes).map_err(|_| {
                    error(
                        OutcomeCode::MappingIntegrity,
                        "committed attribution is not valid UTF-8",
                    )
                })?;
                let mut record = crate::attribution::parse(&text).ok_or_else(|| {
                    error(
                        OutcomeCode::MappingIntegrity,
                        "committed attribution is not a parseable record",
                    )
                })?;
                crate::attribution::remap_prefix(&mut record, &old_root, dest);
                let path = store.root.join("tmp").join(format!("mv-{module}.yaml"));
                write_file(&path, &crate::attribution::to_yaml(&record))?;
                (Some(path), false)
            }
            None => (None, true),
        };

    Ok(RelocationPlan {
        staging,
        receipt_path,
        attribution_path,
        no_verify,
    })
}

/// The placement root a module's committed output currently occupies, read off
/// its own manifest file rather than any placement rule, so a relocation reads
/// where the bytes are and not where the rule now says they should be.
fn derive_old_root(files: &BTreeMap<String, Vec<u8>>, target: &TargetDef) -> Result<String> {
    let suffix = format!("/{}", target.manifest_file);
    let mut roots: Vec<String> = files
        .keys()
        .filter_map(|path| path.strip_suffix(&suffix).map(str::to_string))
        .filter(|root| !root.is_empty())
        .collect();
    roots.sort();
    roots.dedup();
    match roots.len() {
        1 => Ok(roots.remove(0)),
        _ => Err(error(
            OutcomeCode::MappingIntegrity,
            format!(
                "committed output does not carry exactly one {} manifest",
                target.manifest_file
            ),
        )),
    }
}

/// Every discovered crate keyed by the directory name its placement occupies,
/// so a manifest's relative path dependency can be re-expressed against the
/// destination by matching the crate directory it points at.
fn module_placements(sources: &[SourceModule]) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    for source in sources {
        let place = placement_root(source);
        if let Some(name) = place.rsplit('/').next() {
            out.insert(name.to_string(), place);
        }
    }
    out
}

/// Re-root a module's owned files from `old_root` to `dest` and recompute the
/// placement-derived facts a relocation touches: a manifest's relative path
/// dependencies are re-expressed against the destination.
pub fn relocate_files(
    files: &BTreeMap<String, Vec<u8>>,
    old_root: &str,
    dest: &str,
    target: &TargetDef,
    placements: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let prefix = format!("{old_root}/");
    let mut out: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for (path, bytes) in files {
        let rest = path.strip_prefix(&prefix).ok_or_else(|| {
            error(
                OutcomeCode::MappingIntegrity,
                format!("committed path {path:?} is outside the placement root {old_root:?}"),
            )
        })?;
        let new_path = format!("{dest}/{rest}");
        let new_bytes = if rest == target.manifest_file {
            let text = String::from_utf8(bytes.clone()).map_err(|_| {
                error(
                    OutcomeCode::MappingIntegrity,
                    format!("{path}: manifest is not valid UTF-8"),
                )
            })?;
            rewrite_manifest_paths(&text, dest, placements).into_bytes()
        } else {
            bytes.clone()
        };
        out.insert(new_path, new_bytes);
    }
    Ok(out)
}

fn rewrite_manifest_paths(
    text: &str,
    dest: &str,
    placements: &BTreeMap<String, String>,
) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in text.split('\n') {
        lines.push(rewrite_path_line(line, dest, placements));
    }
    lines.join("\n")
}

fn rewrite_path_line(line: &str, dest: &str, placements: &BTreeMap<String, String>) -> String {
    let indent_len = line.len() - line.trim_start().len();
    let indent = &line[..indent_len];
    let body = line.trim_start();
    let Some(rest) = body.strip_prefix("path") else {
        return line.to_string();
    };
    let rest = rest.trim_start();
    let Some(rest) = rest.strip_prefix('=') else {
        return line.to_string();
    };
    let value = rest.trim();
    let Some(inner) = quoted_value(value) else {
        return line.to_string();
    };
    if !(inner.starts_with("./") || inner.starts_with("../")) {
        return line.to_string();
    }
    let Some(name) = inner.rsplit('/').next() else {
        return line.to_string();
    };
    let Some(place) = placements.get(name) else {
        return line.to_string();
    };
    let recomputed = relative_dir(dest, place);
    format!("{indent}path = \"{recomputed}\"")
}

fn quoted_value(value: &str) -> Option<&str> {
    let bytes = value.as_bytes();
    if bytes.len() >= 2 && bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"' {
        Some(&value[1..value.len() - 1])
    } else {
        None
    }
}

/// The `/`-separated relative path from directory `from` to directory `to`,
/// where both are workspace-relative and drawn from the portable grammar.
pub fn relative_dir(from: &str, to: &str) -> String {
    let from_parts: Vec<&str> = from.split('/').filter(|p| !p.is_empty()).collect();
    let to_parts: Vec<&str> = to.split('/').filter(|p| !p.is_empty()).collect();
    let mut common = 0;
    while common < from_parts.len()
        && common < to_parts.len()
        && from_parts[common] == to_parts[common]
    {
        common += 1;
    }
    let mut parts: Vec<String> = Vec::new();
    for _ in common..from_parts.len() {
        parts.push("..".to_string());
    }
    for part in &to_parts[common..] {
        parts.push((*part).to_string());
    }
    if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}
