//! Pure diagnostic builders: frontmatter validity, the DRIFT / prompt-stale
//! status diagnostic, and small helpers. Machine-layer squiggles are built by
//! `ml`. All inputs are document text or already-computed status, so this module
//! performs no filesystem access.

use tower_lsp_server::ls_types::{Diagnostic, DiagnosticSeverity};

use napl_core::scanner::scan_document;

use crate::classify::PromptStatus;
use crate::convert::{range, split_lines};

/// The frontmatter diagnostics to publish and stop on, or `None` when the
/// frontmatter is present and valid so classification should proceed.
#[must_use]
pub fn frontmatter_diagnostics(text: &str) -> Option<Vec<Diagnostic>> {
    let scan = scan_document(text);
    if scan.frontmatter.present {
        if let Some(span) = scan.frontmatter.span {
            let doc_lines = split_lines(text);
            let inner_start = span.start.line;
            let inner_end = span.end.line.min(doc_lines.len().saturating_sub(1));
            let inner = doc_lines
                .get(inner_start..=inner_end)
                .unwrap_or(&[])
                .join("\n");
            if let Err(error) = serde_yaml::from_str::<serde_yaml::Value>(&inner) {
                let (line, character) = error.location().map_or((inner_start, 0), |loc| {
                    (
                        inner_start + loc.line().saturating_sub(1),
                        loc.column().saturating_sub(1),
                    )
                });
                return Some(vec![error_diagnostic(
                    line,
                    character,
                    character + 1,
                    format!("YAML frontmatter error: {error}"),
                )]);
            }
        }
        None
    } else {
        Some(vec![error_diagnostic(
            0,
            0,
            1,
            "missing YAML frontmatter: a prompt file must start with a --- delimited block"
                .to_string(),
        )])
    }
}

/// The diagnostic for a DRIFT or prompt-stale status, or `None` when the prompt
/// is clean or unattributed. `module` is the prompt's module name for the DRIFT
/// remediation text.
#[must_use]
pub fn status_diagnostic(status: PromptStatus, module: &str) -> Option<Diagnostic> {
    match status {
        PromptStatus::Drift { target, file } => {
            let message = format!(
                "DRIFT: generated file {file} was edited — it no longer matches the prompt. \
Resolve: (1) napl reconcile {module} to fold the edit into your prompt (coming soon); \
(2) napl gen {target} --module {module} --force to discard the edit; \
(3) edit the prompt to describe the change, then napl gen {target}."
            );
            Some(Diagnostic {
                range: range(0, 0, 0, 3),
                severity: Some(DiagnosticSeverity::ERROR),
                message,
                source: Some("napl".to_string()),
                ..Diagnostic::default()
            })
        }
        PromptStatus::PromptStale { detail } => Some(Diagnostic {
            range: range(0, 0, 0, 3),
            severity: Some(DiagnosticSeverity::INFORMATION),
            message: format!("prompt changed since last gen ({detail}) — run napl gen"),
            source: Some("napl".to_string()),
            ..Diagnostic::default()
        }),
        PromptStatus::Clean | PromptStatus::Unattributed => None,
    }
}

/// A single-line error diagnostic sourced to `napl`.
#[must_use]
pub fn error_diagnostic(
    line: usize,
    start_char: usize,
    end_char: usize,
    message: String,
) -> Diagnostic {
    Diagnostic {
        range: range(line, start_char, line, end_char),
        severity: Some(DiagnosticSeverity::ERROR),
        message,
        source: Some("napl".to_string()),
        ..Diagnostic::default()
    }
}

/// The prompt's module name, or the empty string when the frontmatter is invalid.
#[must_use]
pub fn module_of(text: &str) -> String {
    napl_core::schemas::parse_frontmatter(text)
        .map(|parsed| parsed.frontmatter.module)
        .unwrap_or_default()
}
