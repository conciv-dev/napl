//! Pure Markdown builders for the hover layer: the reverse-hover blocks on a
//! generated line, the module hover on a prompt token, and the attribution
//! snippet on a prompt body line. All inputs are already-loaded data, so this
//! module performs no filesystem access.

use tower_lsp_server::ls_types::{HoverContents, MarkupContent, MarkupKind};

use napl_core::body_lines::prompt_body_lines;
use napl_core::reverse::{prompt_absolute_lines, ReverseMatch};
use napl_core::schemas::{
    declared_targets_for_module, has_module, AttributionEntry, Ir, ModuleFile, NaplMap,
};

use crate::context::fence_lang;
use crate::convert::split_lines;

const HOVER_CODE_LINES: usize = 40;

/// Wrap a Markdown string as hover contents.
#[must_use]
pub fn markdown_contents(value: String) -> HoverContents {
    HoverContents::Markup(MarkupContent {
        kind: MarkupKind::Markdown,
        value,
    })
}

/// The reverse-hover Markdown blocks for a single match, given its prompt text.
/// The read shell reads each prompt file in turn and appends these, preserving
/// the original per-match read-then-render order.
#[must_use]
pub fn reverse_hover_block(m: &ReverseMatch, text: &str) -> Vec<String> {
    let body = prompt_body_lines(text);
    let (start_line, end_line) = prompt_absolute_lines(body.body_start_line, m.prompt_lines);
    let doc_lines = split_lines(text);
    let sentence = doc_lines
        .get(start_line..=end_line.min(doc_lines.len().saturating_sub(1)))
        .unwrap_or(&[])
        .join("\n");
    let base = basename(&m.prompt_file);
    let note = if m.note.is_empty() { "prompt" } else { &m.note };
    vec![
        format!("**⇠ {base}:{}** — {note}", start_line + 1),
        sentence
            .split('\n')
            .map(|s| format!("> {s}"))
            .collect::<Vec<_>>()
            .join("\n"),
        String::new(),
    ]
}

/// The module hover Markdown, given the map, optional IR, the chosen
/// implementation file, and its already-read source (`None` when missing).
#[must_use]
pub fn module_markdown(
    module: &str,
    map: &NaplMap,
    ir: Option<&Ir>,
    implementation: Option<&ModuleFile>,
    code: Option<&str>,
) -> String {
    if !has_module(map, module) {
        return format!("**module `{module}`** — not generated yet — run `napl gen`.");
    }

    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("### module `{module}`"));
    let declared = declared_targets_for_module(map, module);
    let targets = if declared.is_empty() {
        "(none)".to_string()
    } else {
        declared.join(", ")
    };
    lines.push(format!("**targets:** {targets}"));

    if let Some(ir) = ir {
        if !ir.functions.is_empty() {
            lines.push(String::new());
            lines.push("**signatures (IR)**".to_string());
            for function in &ir.functions {
                lines.push(format!("- `{}`", function.signature));
            }
        }
    }

    let Some(implementation) = implementation else {
        lines.push(String::new());
        lines.push("_no generated code yet — run `napl gen`._".to_string());
        return lines.join("\n");
    };

    let Some(code) = code else {
        lines.push(String::new());
        lines.push(format!(
            "_generated file missing: `{}` — run `napl gen`._",
            implementation.file_path
        ));
        return lines.join("\n");
    };

    let code_lines = split_lines(code);
    let snippet = code_lines
        .iter()
        .take(HOVER_CODE_LINES)
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    let truncated = if code_lines.len() > HOVER_CODE_LINES {
        "\n…"
    } else {
        ""
    };
    lines.push(String::new());
    lines.push(format!(
        "**generated ({}) — `{}`**",
        implementation.target, implementation.file_path
    ));
    lines.push(format!("```{}", fence_lang(&implementation.file_path)));
    lines.push(format!("{snippet}{truncated}"));
    lines.push("```".to_string());
    lines.join("\n")
}

/// The attribution hover Markdown for the entries covering a prompt body line,
/// given each entry's already-read generated source (aligned to `entries`).
#[must_use]
pub fn attribution_markdown(
    entries: &[&AttributionEntry],
    codes: &[Option<String>],
) -> Option<String> {
    let mut lines: Vec<String> = Vec::new();
    for (entry, code) in entries.iter().zip(codes) {
        let heading = if entry.note.is_empty() {
            "implemented by"
        } else {
            &entry.note
        };
        lines.push(format!(
            "**{heading}** — `{}` lines {}–{}",
            entry.file, entry.lines.start, entry.lines.end
        ));
        if let Some(code) = code {
            let code_lines = split_lines(code);
            let start = entry.lines.start as usize - 1;
            let end = (entry.lines.end as usize).min(code_lines.len());
            if start < end {
                let snippet = code_lines[start..end].join("\n");
                lines.push(format!("```{}", fence_lang(&entry.file)));
                lines.push(snippet);
                lines.push("```".to_string());
            }
        }
    }
    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}

fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}
