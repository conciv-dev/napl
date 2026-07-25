use napl_lsp::classify::PromptStatus;
use napl_lsp::diagnostics_render::{
    error_diagnostic, frontmatter_diagnostics, module_of, status_diagnostic,
};
use tower_lsp_server::ls_types::{Diagnostic, DiagnosticSeverity, Position, Range};

const RAW: &str = "---\nmodule: greeting\ntargets: [typescript]\n---\nGreet a user.\n";

fn range(start_line: u32, start_char: u32, end_line: u32, end_char: u32) -> Range {
    Range {
        start: Position {
            line: start_line,
            character: start_char,
        },
        end: Position {
            line: end_line,
            character: end_char,
        },
    }
}

fn napl_diagnostic(range: Range, severity: DiagnosticSeverity, message: &str) -> Diagnostic {
    Diagnostic {
        range,
        severity: Some(severity),
        message: message.to_string(),
        source: Some("napl".to_string()),
        ..Diagnostic::default()
    }
}

#[test]
fn frontmatter_diagnostics_none_for_valid_prompt() {
    assert_eq!(frontmatter_diagnostics(RAW), None);
}

#[test]
fn frontmatter_diagnostics_flags_missing_frontmatter() {
    assert_eq!(
        frontmatter_diagnostics("no frontmatter here\n"),
        Some(vec![napl_diagnostic(
            range(0, 0, 0, 1),
            DiagnosticSeverity::ERROR,
            "missing YAML frontmatter: a prompt file must start with a --- delimited block"
        )])
    );
}

#[test]
fn frontmatter_diagnostics_flags_invalid_yaml() {
    let diagnostics = frontmatter_diagnostics("---\na: b: c\n---\nbody\n").expect("expected diagnostics");
    assert_eq!(diagnostics.len(), 1);
    let diagnostic = &diagnostics[0];
    assert_eq!(diagnostic.range, range(1, 4, 1, 5));
    assert_eq!(diagnostic.severity, Some(DiagnosticSeverity::ERROR));
    assert_eq!(diagnostic.source.as_deref(), Some("napl"));
    assert_eq!(diagnostic.code, None);
    assert_eq!(diagnostic.code_description, None);
    assert_eq!(diagnostic.related_information, None);
    assert_eq!(diagnostic.tags, None);
    assert_eq!(diagnostic.data, None);
    assert!(
        diagnostic.message.starts_with("YAML frontmatter error:"),
        "unexpected message suffix: {}",
        diagnostic.message
    );
}

#[test]
fn status_diagnostic_renders_drift_remediation() {
    let diagnostic = status_diagnostic(
        PromptStatus::Drift {
            target: "typescript".to_string(),
            file: "greeting.ts".to_string(),
        },
        "greeting",
    )
    .unwrap();
    assert_eq!(
        diagnostic,
        napl_diagnostic(
            range(0, 0, 0, 3),
            DiagnosticSeverity::ERROR,
            "DRIFT: generated file greeting.ts was edited — it no longer matches the prompt. \
Resolve: (1) napl reconcile greeting to fold the edit into your prompt (coming soon); \
(2) napl gen typescript --module greeting --force to discard the edit; \
(3) edit the prompt to describe the change, then napl gen typescript."
        )
    );
}

#[test]
fn status_diagnostic_renders_prompt_stale() {
    let diagnostic = status_diagnostic(
        PromptStatus::PromptStale {
            detail: "prompt changed since gen".to_string(),
        },
        "greeting",
    )
    .unwrap();
    assert_eq!(
        diagnostic,
        napl_diagnostic(
            range(0, 0, 0, 3),
            DiagnosticSeverity::INFORMATION,
            "prompt changed since last gen (prompt changed since gen) — run napl gen"
        )
    );
}

#[test]
fn status_diagnostic_none_for_clean() {
    assert!(status_diagnostic(PromptStatus::Clean, "greeting").is_none());
}

#[test]
fn status_diagnostic_none_for_unattributed() {
    assert!(status_diagnostic(PromptStatus::Unattributed, "greeting").is_none());
}

#[test]
fn error_diagnostic_builds_single_line_napl_error() {
    assert_eq!(
        error_diagnostic(5, 2, 7, "boom".to_string()),
        napl_diagnostic(range(5, 2, 5, 7), DiagnosticSeverity::ERROR, "boom")
    );
}

#[test]
fn module_of_reads_module_name() {
    assert_eq!(module_of(RAW), "greeting");
}

#[test]
fn module_of_empty_for_invalid_frontmatter() {
    assert_eq!(module_of("no frontmatter here\n"), "");
}
