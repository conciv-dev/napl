use lsp_classify::PromptStatus;
use lsp_convert::{range, split_lines};
use schemas_frontmatter::parse_frontmatter;
use tower_lsp_server::ls_types::{Diagnostic, DiagnosticSeverity};

/// A single-line error diagnostic sourced from `napl`.
pub fn error_diagnostic(
    line: usize,
    start_char: usize,
    end_char: usize,
    message: String,
) -> Diagnostic {
    Diagnostic {
        range: range(line, start_char, line, end_char),
        severity: Some(DiagnosticSeverity::ERROR),
        source: Some("napl".to_string()),
        message,
        ..Default::default()
    }
}

/// Diagnostics to publish and stop on, or `None` when frontmatter is present and valid.
pub fn frontmatter_diagnostics(text: &str) -> Option<Vec<Diagnostic>> {
    let scan = scanner::scan(text);

    if !scan.frontmatter.present {
        return Some(vec![error_diagnostic(
            0,
            0,
            1,
            "missing YAML frontmatter: a prompt file must start with a --- delimited block"
                .to_string(),
        )]);
    }

    let span = scan.frontmatter.span?;
    let lines = split_lines(text);
    let inner_start = span.start.line;
    let inner_end = span.end.line.min(lines.len().saturating_sub(1));
    let inner = lines
        .get(inner_start..=inner_end)
        .map(|block| block.join("\n"))
        .unwrap_or_default();

    let err = serde_yaml::from_str::<serde_yaml::Value>(&inner).err()?;
    let (line, character) = match err.location() {
        Some(location) => (
            inner_start + location.line().saturating_sub(1),
            location.column().saturating_sub(1),
        ),
        None => (inner_start, 0),
    };

    Some(vec![error_diagnostic(
        line,
        character,
        character + 1,
        format!("YAML frontmatter error: {err}"),
    )])
}

/// The diagnostic for a prompt's computed status, or `None` when nothing needs reporting.
pub fn status_diagnostic(status: PromptStatus, module: &str) -> Option<Diagnostic> {
    match status {
        PromptStatus::Drift { target, file } => Some(Diagnostic {
            range: range(0, 0, 0, 3),
            severity: Some(DiagnosticSeverity::ERROR),
            source: Some("napl".to_string()),
            message: format!(
                "DRIFT: generated file {file} was edited \u{2014} it no longer matches the prompt. Resolve: (1) napl reconcile {module} to fold the edit into your prompt (coming soon); (2) napl gen {target} --module {module} --force to discard the edit; (3) edit the prompt to describe the change, then napl gen {target}."
            ),
            ..Default::default()
        }),
        PromptStatus::PromptStale { detail } => Some(Diagnostic {
            range: range(0, 0, 0, 3),
            severity: Some(DiagnosticSeverity::INFORMATION),
            source: Some("napl".to_string()),
            message: format!("prompt changed since last gen ({detail}) \u{2014} run napl gen"),
            ..Default::default()
        }),
        PromptStatus::Clean | PromptStatus::Unattributed => None,
    }
}

/// The prompt's module name, or an empty string when its frontmatter is invalid.
pub fn module_of(text: &str) -> String {
    parse_frontmatter(text)
        .map(|parsed| parsed.frontmatter.module)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = "---\nmodule: greeting\ntargets: [rust]\n---\nSay hello.\n";

    #[test]
    fn missing_frontmatter_reports_one_error_at_the_document_start() {
        let diagnostics = frontmatter_diagnostics("no frontmatter here\n").expect("diagnostics");
        assert_eq!(diagnostics.len(), 1);
        let diagnostic = &diagnostics[0];
        assert_eq!(
            diagnostic.message,
            "missing YAML frontmatter: a prompt file must start with a --- delimited block"
        );
        assert_eq!(diagnostic.range, range(0, 0, 0, 1));
        assert_eq!(diagnostic.severity, Some(DiagnosticSeverity::ERROR));
        assert_eq!(diagnostic.source.as_deref(), Some("napl"));
    }

    #[test]
    fn valid_frontmatter_yields_no_diagnostics() {
        assert!(frontmatter_diagnostics(VALID).is_none());
    }

    #[test]
    fn an_empty_frontmatter_block_yields_no_diagnostics() {
        assert!(frontmatter_diagnostics("---\n---\nbody\n").is_none());
    }

    #[test]
    fn frontmatter_without_a_module_key_is_still_valid_yaml() {
        assert!(frontmatter_diagnostics("---\ndeps: []\n---\nbody\n").is_none());
    }

    #[test]
    fn malformed_yaml_reports_a_line_offset_by_the_inner_start() {
        let text = "---\nmodule: greeting\n  bad: indent\n---\nbody\n";
        let diagnostics = frontmatter_diagnostics(text).expect("diagnostics");
        assert_eq!(diagnostics.len(), 1);
        let diagnostic = &diagnostics[0];
        assert!(diagnostic.message.starts_with("YAML frontmatter error: "));
        assert_eq!(diagnostic.severity, Some(DiagnosticSeverity::ERROR));
        assert_eq!(diagnostic.source.as_deref(), Some("napl"));
        assert!(diagnostic.range.start.line >= 1);
        assert_eq!(diagnostic.range.start.line, diagnostic.range.end.line);
        assert_eq!(
            diagnostic.range.end.character,
            diagnostic.range.start.character + 1
        );
    }

    #[test]
    fn malformed_yaml_points_at_the_offending_document_line() {
        let text = "---\nmodule: greeting\ndeps: [a, b\n---\nbody\n";
        let diagnostics = frontmatter_diagnostics(text).expect("diagnostics");
        let diagnostic = &diagnostics[0];
        let err = serde_yaml::from_str::<serde_yaml::Value>("module: greeting\ndeps: [a, b")
            .expect_err("invalid yaml");
        let location = err.location().expect("location");
        assert_eq!(
            diagnostic.range.start.line as usize,
            1 + location.line().saturating_sub(1)
        );
        assert_eq!(
            diagnostic.range.start.character as usize,
            location.column().saturating_sub(1)
        );
    }

    #[test]
    fn drift_status_renders_the_full_resolution_message() {
        let status = PromptStatus::Drift {
            target: "rust".to_string(),
            file: "src/rust/greeting/src/lib.rs".to_string(),
        };
        let diagnostic = status_diagnostic(status, "greeting").expect("diagnostic");
        assert_eq!(
            diagnostic.message,
            "DRIFT: generated file src/rust/greeting/src/lib.rs was edited \u{2014} it no longer matches the prompt. Resolve: (1) napl reconcile greeting to fold the edit into your prompt (coming soon); (2) napl gen rust --module greeting --force to discard the edit; (3) edit the prompt to describe the change, then napl gen rust."
        );
        assert_eq!(diagnostic.severity, Some(DiagnosticSeverity::ERROR));
        assert_eq!(diagnostic.source.as_deref(), Some("napl"));
        assert_eq!(diagnostic.range, range(0, 0, 0, 3));
    }

    #[test]
    fn stale_status_renders_the_detail_and_the_run_hint() {
        let status = PromptStatus::PromptStale {
            detail: "never generated".to_string(),
        };
        let diagnostic = status_diagnostic(status, "greeting").expect("diagnostic");
        assert_eq!(
            diagnostic.message,
            "prompt changed since last gen (never generated) \u{2014} run napl gen"
        );
        assert_eq!(diagnostic.severity, Some(DiagnosticSeverity::INFORMATION));
        assert_eq!(diagnostic.source.as_deref(), Some("napl"));
        assert_eq!(diagnostic.range, range(0, 0, 0, 3));
    }

    #[test]
    fn clean_and_unattributed_statuses_report_nothing() {
        assert!(status_diagnostic(PromptStatus::Clean, "greeting").is_none());
        assert!(status_diagnostic(PromptStatus::Unattributed, "greeting").is_none());
    }

    #[test]
    fn error_diagnostic_covers_a_single_line_span() {
        let diagnostic = error_diagnostic(4, 2, 9, "boom".to_string());
        assert_eq!(diagnostic.range, range(4, 2, 4, 9));
        assert_eq!(diagnostic.severity, Some(DiagnosticSeverity::ERROR));
        assert_eq!(diagnostic.source.as_deref(), Some("napl"));
        assert_eq!(diagnostic.message, "boom");
        assert_eq!(diagnostic.code, None);
        assert_eq!(diagnostic.tags, None);
        assert_eq!(diagnostic.related_information, None);
    }

    #[test]
    fn module_of_reads_the_frontmatter_module() {
        assert_eq!(module_of(VALID), "greeting");
    }

    #[test]
    fn module_of_is_empty_for_invalid_frontmatter() {
        assert_eq!(module_of("no frontmatter here\n"), "");
        assert_eq!(module_of("---\nmodule: \"\"\n---\nbody\n"), "");
        assert_eq!(module_of("---\ndeps: []\n---\nbody\n"), "");
    }
}
