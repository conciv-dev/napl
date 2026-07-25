//! Diagnostics read path: frontmatter validity, DRIFT / prompt-stale status, and
//! machine-layer (.mapl) squiggles. Generated files carry no diagnostics. This
//! layer resolves the workspace and reads the map, generated files (for drift),
//! and machine layer; the pure assembly lives in `diagnostics_render` and `ml`.

use std::path::Path;

use tower_lsp_server::ls_types::Diagnostic;

use napl_core::body_lines::prompt_body_lines;
use napl_core::reverse::parse_generated_path;

use crate::context::rel_to;
use crate::convert::split_lines;
use crate::diagnostics_render::{
    error_diagnostic, frontmatter_diagnostics, module_of, status_diagnostic,
};
use crate::ml::ml_diagnostics;
use crate::state::{classify_prompt, find_workspace_root, load_ml, read_map};

/// Compute the diagnostics to publish for a document, or an empty vector when it
/// is outside a workspace or is a generated source file.
#[must_use]
pub fn compute(doc_path: &Path, doc_text: &str) -> Vec<Diagnostic> {
    let Some(root) = find_workspace_root(doc_path) else {
        return Vec::new();
    };
    let rel_path = rel_to(&root, doc_path);
    if parse_generated_path(&rel_path).is_some() {
        return Vec::new();
    }
    compute_prompt_diagnostics(&root, &rel_path, doc_text)
}

fn compute_prompt_diagnostics(root: &Path, rel_path: &str, text: &str) -> Vec<Diagnostic> {
    if let Some(diagnostics) = frontmatter_diagnostics(text) {
        return diagnostics;
    }

    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    let map = read_map(root);
    let status = match classify_prompt(root, rel_path, text, &map) {
        Ok(status) => status,
        Err(message) => {
            diagnostics.push(error_diagnostic(0, 0, 3, message));
            return diagnostics;
        }
    };

    if let Some(diagnostic) = status_diagnostic(status, &module_of(text)) {
        diagnostics.push(diagnostic);
    }

    append_ml_diagnostics(root, text, &mut diagnostics);
    diagnostics
}

fn append_ml_diagnostics(root: &Path, text: &str, diagnostics: &mut Vec<Diagnostic>) {
    let module = module_of(text);
    if module.is_empty() {
        return;
    }
    let Some(ml) = load_ml(root, &module) else {
        return;
    };
    let body = prompt_body_lines(text);
    let doc_lines = split_lines(text);
    diagnostics.extend(ml_diagnostics(&ml, body.body_start_line, &doc_lines));
}
