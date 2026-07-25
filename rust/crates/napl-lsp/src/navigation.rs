//! Navigation read path: definition, references, and CodeLens. Definition and
//! references work both directions - a prompt line resolves to its generated
//! source location(s), and a generated line resolves back to the prompt
//! sentence(s) that own it. This layer resolves the workspace and reads the map,
//! attribution, and prompt/generated source; the pure assembly lives in
//! `navigation_render`.

use std::path::Path;

use tower_lsp_server::ls_types::{CodeLens, GotoDefinitionResponse, Location, Position};

use napl_core::hash::content_hash;
use napl_core::reverse::{
    dedupe_matches, is_file_drifted, reverse_matches, ReverseMatch,
};
use napl_core::schemas::{entries_at_body_line, files_for_module, has_module, ModuleFile};
use napl_core::scanner::{find_target_at_position, scan_document, Target};

use crate::context::{mechanical_label, ordered_files, resolve_body_context, GeneratedContext};
use crate::convert::{range, uri_for_path};
use crate::navigation_render::{code_lenses, entry_location, LensInput};
use crate::state::{
    find_workspace_root, load_attribution, load_mechanical, prompt_location, read_map,
    resolve_generated_context,
};

/// Resolve the definition(s) at a position.
#[must_use]
pub fn definition(
    doc_path: &Path,
    doc_text: &str,
    position: Position,
) -> Option<GotoDefinitionResponse> {
    let root = find_workspace_root(doc_path)?;

    if let Some(ctx) = resolve_generated_context(&root, doc_path) {
        return Some(GotoDefinitionResponse::Array(reverse_definition(
            &root,
            &ctx,
            position.line as usize,
        )));
    }

    let scan = scan_document(doc_text);
    let scan_pos = napl_core::scanner::Position {
        line: position.line as usize,
        character: position.character as usize,
    };
    if let Some(target) = find_target_at_position(&scan, scan_pos) {
        let module = target_module(&target);
        let map = read_map(&root);
        if !has_module(&map, module) {
            return None;
        }
        let mut locations = Vec::new();
        for file in ordered_files(files_for_module(&map, module), |f: &ModuleFile| {
            f.file_path.as_str()
        }) {
            let abs = root.join(&file.file_path);
            if !abs.exists() {
                continue;
            }
            if let Some(uri) = uri_for_path(&abs) {
                locations.push(Location {
                    uri,
                    range: range(0, 0, 0, 0),
                });
            }
        }
        return Some(GotoDefinitionResponse::Array(locations));
    }

    let context = resolve_body_context(doc_text, position.line)?;
    let attribution = load_attribution(&root, &context.module)?;
    let entries = entries_at_body_line(&attribution, context.body_line);
    if entries.is_empty() {
        return None;
    }
    let mut locations = Vec::new();
    for entry in entries {
        let abs = root
            .join(".napl")
            .join("src")
            .join(&attribution.target)
            .join(&entry.file);
        let Ok(code) = std::fs::read_to_string(&abs) else {
            continue;
        };
        if let Some(location) = entry_location(&abs, entry, &code) {
            locations.push(location);
        }
    }
    Some(GotoDefinitionResponse::Array(locations))
}

/// Resolve references - only the generated→prompt direction, matching the TS LSP.
#[must_use]
pub fn references(doc_path: &Path, position: Position) -> Option<Vec<Location>> {
    let root = find_workspace_root(doc_path)?;
    let ctx = resolve_generated_context(&root, doc_path)?;
    reverse_references(&root, &ctx, position.line as usize)
}

/// CodeLenses for a generated file: one per owning prompt sentence.
#[must_use]
pub fn code_lens(doc_path: &Path, doc_text: &str) -> Vec<CodeLens> {
    let Some(root) = find_workspace_root(doc_path) else {
        return Vec::new();
    };
    let Some(ctx) = resolve_generated_context(&root, doc_path) else {
        return Vec::new();
    };
    reverse_code_lenses(&root, &ctx, doc_text)
}

fn target_module(target: &Target) -> &str {
    match target {
        Target::ModuleValue { module, .. }
        | Target::Dep { module, .. }
        | Target::Ref { module, .. } => module,
    }
}

fn reverse_definition(root: &Path, ctx: &GeneratedContext, line: usize) -> Vec<Location> {
    let matches = dedupe_matches(&reverse_matches(
        &ctx.sources,
        &ctx.info.target,
        &ctx.info.target_rel_path,
        Some(line as u32 + 1),
    ));
    let mut locations: Vec<Location> = matches
        .iter()
        .filter_map(|m| prompt_location(root, m))
        .collect();
    if locations.is_empty() {
        locations = file_level_prompt_fallback(root, ctx);
    }
    locations
}

fn file_level_prompt_fallback(root: &Path, ctx: &GeneratedContext) -> Vec<Location> {
    let Some(record) = ctx.map.files.get(&ctx.rel_full) else {
        return Vec::new();
    };
    let mut locations = Vec::new();
    for prompt_file in &record.prompts {
        let abs = root.join(prompt_file);
        if !abs.exists() {
            continue;
        }
        if let Some(uri) = uri_for_path(&abs) {
            locations.push(Location {
                uri,
                range: range(0, 0, 0, 0),
            });
        }
    }
    locations
}

fn reverse_references(root: &Path, ctx: &GeneratedContext, line: usize) -> Option<Vec<Location>> {
    let mut matches = reverse_matches(
        &ctx.sources,
        &ctx.info.target,
        &ctx.info.target_rel_path,
        Some(line as u32 + 1),
    );
    if matches.is_empty() {
        matches = reverse_matches(&ctx.sources, &ctx.info.target, &ctx.info.target_rel_path, None);
    }
    let locations: Vec<Location> = dedupe_matches(&matches)
        .iter()
        .filter_map(|m| prompt_location(root, m))
        .collect();
    if locations.is_empty() {
        None
    } else {
        Some(locations)
    }
}

fn reverse_code_lenses(root: &Path, ctx: &GeneratedContext, current_text: &str) -> Vec<CodeLens> {
    let matches = reverse_matches(&ctx.sources, &ctx.info.target, &ctx.info.target_rel_path, None);
    if matches.is_empty() {
        return Vec::new();
    }
    let recorded_hash = ctx.map.files.get(&ctx.rel_full).map(|f| f.hash.as_str());
    let drifted = is_file_drifted(recorded_hash, &content_hash(current_text));
    let mechanical = load_mechanical(root, &ctx.info);

    let mut sorted: Vec<ReverseMatch> = matches;
    sorted.sort_by_key(|m| m.code_lines.start);

    let inputs: Vec<LensInput> = sorted
        .iter()
        .filter_map(|m| {
            let location = prompt_location(root, m)?;
            let mech_label = mechanical
                .as_ref()
                .and_then(|mech| mechanical_label(mech, m.code_lines.start as usize));
            Some(LensInput {
                prompt_basename: basename(&m.prompt_file).to_string(),
                code_lines_start: m.code_lines.start as usize,
                note: m.note.clone(),
                location,
                mech_label,
            })
        })
        .collect();

    code_lenses(&inputs, drifted)
}

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}
