//! Hover read path: resolves the workspace and loads the map, attribution,
//! machine-layer, IR, and generated/prompt source needed for a hover, then
//! delegates the Markdown assembly to the pure `hover_render` layer.

use std::path::Path;

use tower_lsp_server::ls_types::{Hover, Position};

use napl_core::body_lines::prompt_body_lines;
use napl_core::reverse::{dedupe_matches, reverse_matches};
use napl_core::schemas::{
    entries_at_body_line, files_for_module, has_module, ml_entries_at_body_line, Attribution,
    AttributionEntry, ModuleFile,
};
use napl_core::scanner::{find_target_at_position, scan_document, Target};

use crate::context::{mechanical_label, ordered_files, resolve_body_context, GeneratedContext};
use crate::convert::{range, scan_span};
use crate::hover_render::{
    attribution_markdown, markdown_contents, module_markdown, reverse_hover_block,
};
use crate::ml::ml_hover_markdown;
use crate::state::{
    find_workspace_root, load_attribution, load_ir, load_ml, load_mechanical, read_map,
    resolve_generated_context,
};

/// Compute the hover for a position in a NAPL-related document.
#[must_use]
pub fn hover(doc_path: &Path, doc_text: &str, position: Position) -> Option<Hover> {
    let root = find_workspace_root(doc_path)?;

    if let Some(ctx) = resolve_generated_context(&root, doc_path) {
        return reverse_hover_at(&root, &ctx, position.line as usize);
    }

    let scan = scan_document(doc_text);
    let scan_pos = napl_core::scanner::Position {
        line: position.line as usize,
        character: position.character as usize,
    };
    if let Some(target) = find_target_at_position(&scan, scan_pos) {
        let (module, span) = target_parts(&target);
        let markdown = build_hover_markdown(&root, module);
        return Some(Hover {
            contents: markdown_contents(markdown),
            range: Some(scan_span(span)),
        });
    }

    let context = resolve_body_context(doc_text, position.line)?;
    let attribution = load_attribution(&root, &context.module);
    let ml = load_ml(&root, &context.module);
    let attr_entries: Vec<&AttributionEntry> = attribution
        .as_ref()
        .map(|a| entries_at_body_line(a, context.body_line))
        .unwrap_or_default();
    let ml_entries = ml
        .as_ref()
        .map(|m| ml_entries_at_body_line(m, context.body_line))
        .unwrap_or_default();
    if attr_entries.is_empty() && ml_entries.is_empty() {
        return None;
    }

    let mut sections: Vec<String> = Vec::new();
    if let Some(attribution) = &attribution {
        if !attr_entries.is_empty() {
            if let Some(markdown) = build_attribution_hover(&root, attribution, &attr_entries) {
                sections.push(markdown);
            }
        }
    }
    if !ml_entries.is_empty() {
        sections.push(ml_hover_markdown(&ml_entries));
    }
    if sections.is_empty() {
        return None;
    }

    let body_start = prompt_body_lines(doc_text).body_start_line;
    let min_start = attr_entries
        .iter()
        .map(|e| e.prompt_lines.start)
        .chain(ml_entries.iter().map(|e| e.prompt_lines.start))
        .min()
        .unwrap_or(1);
    let max_end = attr_entries
        .iter()
        .map(|e| e.prompt_lines.end)
        .chain(ml_entries.iter().map(|e| e.prompt_lines.end))
        .max()
        .unwrap_or(1);
    let start_line = body_start + min_start as usize - 1;
    let end_line = body_start + max_end as usize - 1;
    Some(Hover {
        contents: markdown_contents(sections.join("\n\n---\n\n")),
        range: Some(range(start_line, 0, end_line, 200)),
    })
}

fn target_parts(target: &Target) -> (&str, napl_core::scanner::Span) {
    match target {
        Target::ModuleValue { module, span }
        | Target::Dep { module, span, .. }
        | Target::Ref { module, span } => (module, *span),
    }
}

fn reverse_hover_at(root: &Path, ctx: &GeneratedContext, line: usize) -> Option<Hover> {
    let matches = reverse_matches(
        &ctx.sources,
        &ctx.info.target,
        &ctx.info.target_rel_path,
        Some(line as u32 + 1),
    );
    let mechanical = load_mechanical(root, &ctx.info);
    let mech_label = mechanical
        .as_ref()
        .and_then(|m| mechanical_label(m, line + 1));
    if matches.is_empty() && mech_label.is_none() {
        return None;
    }

    let mut blocks: Vec<String> = Vec::new();
    if let Some(label) = mech_label {
        blocks.push(format!("**{label}**"));
        blocks.push(String::new());
    }
    for m in dedupe_matches(&matches) {
        let Ok(text) = std::fs::read_to_string(root.join(&m.prompt_file)) else {
            continue;
        };
        blocks.extend(reverse_hover_block(&m, &text));
    }
    if blocks.is_empty() {
        return None;
    }
    Some(Hover {
        contents: markdown_contents(blocks.join("\n")),
        range: None,
    })
}

fn build_hover_markdown(root: &Path, module: &str) -> String {
    let map = read_map(root);
    if !has_module(&map, module) {
        return module_markdown(module, &map, None, None, None);
    }
    let ir = load_ir(root, module);
    let files = ordered_files(files_for_module(&map, module), |f: &ModuleFile| {
        f.file_path.as_str()
    });
    let implementation = files.first();
    let code = implementation
        .and_then(|impl_file| std::fs::read_to_string(root.join(&impl_file.file_path)).ok());
    module_markdown(module, &map, ir.as_ref(), implementation, code.as_deref())
}

fn build_attribution_hover(
    root: &Path,
    attribution: &Attribution,
    entries: &[&AttributionEntry],
) -> Option<String> {
    let codes: Vec<Option<String>> = entries
        .iter()
        .map(|entry| {
            let abs = root
                .join(".napl")
                .join("src")
                .join(&attribution.target)
                .join(&entry.file);
            std::fs::read_to_string(abs).ok()
        })
        .collect();
    attribution_markdown(entries, &codes)
}
