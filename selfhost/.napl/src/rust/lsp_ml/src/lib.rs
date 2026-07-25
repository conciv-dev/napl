use lsp_convert::{range, utf16_len};
use schemas_ml::{Ml, MlEntry, MlKind};
use tower_lsp_server::ls_types::{Diagnostic, DiagnosticSeverity};

/// The editor severity for a machine-layer entry kind.
pub fn ml_severity(kind: MlKind) -> DiagnosticSeverity {
    match kind {
        MlKind::Ambiguity => DiagnosticSeverity::ERROR,
        MlKind::Assumption | MlKind::NoOp => DiagnosticSeverity::WARNING,
        MlKind::Note => DiagnosticSeverity::INFORMATION,
    }
}

/// One diagnostic per machine-layer entry, in entry order.
pub fn ml_diagnostics(ml: &Ml, body_start_line: usize, doc_lines: &[&str]) -> Vec<Diagnostic> {
    ml.entries
        .iter()
        .map(|entry| {
            let start_line = body_start_line + entry.prompt_lines.start as usize - 1;
            let end_line = body_start_line + entry.prompt_lines.end as usize - 1;
            let end_char = doc_lines.get(end_line).map(|line| utf16_len(line)).unwrap_or(200);

            Diagnostic {
                range: range(start_line, 0, end_line, end_char),
                severity: Some(ml_severity(entry.kind)),
                message: entry.message.clone(),
                source: Some("napl-mapl".to_string()),
                ..Default::default()
            }
        })
        .collect()
}

fn kind_label(kind: MlKind) -> &'static str {
    match kind {
        MlKind::Ambiguity => "ambiguity",
        MlKind::Assumption => "assumption",
        MlKind::Note => "note",
        MlKind::NoOp => "no-op",
    }
}

/// The `machine says` hover section for the given machine-layer entries.
pub fn ml_hover_markdown(entries: &[&MlEntry]) -> String {
    let mut lines = vec!["**machine says**".to_string(), String::new()];

    for entry in entries {
        lines.push(format!(
            "- _{}_ \u{2014} {}",
            kind_label(entry.kind),
            entry.message
        ));

        if !entry.reasoning.trim().is_empty() {
            lines.push(format!("  {}", entry.reasoning));
        }

        if let Some(suggestion) = entry
            .suggestion
            .as_ref()
            .filter(|suggestion| !suggestion.trim().is_empty())
        {
            lines.push("```".to_string());
            lines.push(suggestion.clone());
            lines.push("```".to_string());
        }
    }

    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use schemas_line_range::LineRange;

    fn entry(kind: MlKind, message: &str, start: u32, end: u32) -> MlEntry {
        MlEntry {
            prompt_lines: LineRange::new(start, end),
            kind,
            message: message.to_string(),
            reasoning: String::new(),
            suggestion: None,
        }
    }

    fn ml(entries: Vec<MlEntry>) -> Ml {
        Ml {
            module: "demo".to_string(),
            target: "rust".to_string(),
            entries,
        }
    }

    #[test]
    fn severity_maps_each_kind() {
        assert_eq!(ml_severity(MlKind::Ambiguity), DiagnosticSeverity::ERROR);
        assert_eq!(ml_severity(MlKind::Assumption), DiagnosticSeverity::WARNING);
        assert_eq!(ml_severity(MlKind::NoOp), DiagnosticSeverity::WARNING);
        assert_eq!(ml_severity(MlKind::Note), DiagnosticSeverity::INFORMATION);
    }

    #[test]
    fn diagnostics_offset_prompt_lines_by_the_body_start() {
        let doc = vec!["---", "module: demo", "---", "hello", "world wide"];
        let value = ml(vec![entry(MlKind::Note, "note here", 1, 2)]);

        let diagnostics = ml_diagnostics(&value, 3, &doc);

        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].range, range(3, 0, 4, 10));
        assert_eq!(diagnostics[0].message, "note here");
        assert_eq!(diagnostics[0].source.as_deref(), Some("napl-mapl"));
        assert_eq!(
            diagnostics[0].severity,
            Some(DiagnosticSeverity::INFORMATION)
        );
    }

    #[test]
    fn diagnostics_measure_the_end_line_in_utf16_units() {
        let doc = vec!["a\u{1F9D1}b"];
        let value = ml(vec![entry(MlKind::Ambiguity, "odd literal", 1, 1)]);

        let diagnostics = ml_diagnostics(&value, 0, &doc);

        assert_eq!(diagnostics[0].range, range(0, 0, 0, 4));
        assert_eq!(diagnostics[0].severity, Some(DiagnosticSeverity::ERROR));
    }

    #[test]
    fn diagnostics_fall_back_to_character_two_hundred_past_the_document_end() {
        let doc = vec!["only line"];
        let value = ml(vec![entry(MlKind::Assumption, "assumed", 1, 9)]);

        let diagnostics = ml_diagnostics(&value, 0, &doc);

        assert_eq!(diagnostics[0].range, range(0, 0, 8, 200));
    }

    #[test]
    fn diagnostics_preserve_entry_order() {
        let doc = vec!["one", "two", "three"];
        let value = ml(vec![
            entry(MlKind::Note, "first", 1, 1),
            entry(MlKind::NoOp, "second", 2, 3),
        ]);

        let diagnostics = ml_diagnostics(&value, 0, &doc);

        let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(messages, vec!["first", "second"]);
        assert_eq!(diagnostics[1].range, range(1, 0, 2, 5));
        assert_eq!(diagnostics[1].severity, Some(DiagnosticSeverity::WARNING));
    }

    #[test]
    fn diagnostics_are_empty_without_entries() {
        assert!(ml_diagnostics(&ml(Vec::new()), 0, &["a"]).is_empty());
    }

    #[test]
    fn hover_with_no_entries_is_the_header_and_a_trailing_newline() {
        assert_eq!(ml_hover_markdown(&[]), "**machine says**\n");
    }

    #[test]
    fn hover_renders_one_dashed_line_per_entry() {
        let a = entry(MlKind::Ambiguity, "odd literal", 1, 1);
        let b = entry(MlKind::NoOp, "nothing to do", 2, 2);

        assert_eq!(
            ml_hover_markdown(&[&a, &b]),
            "**machine says**\n\n- _ambiguity_ \u{2014} odd literal\n- _no-op_ \u{2014} nothing to do"
        );
    }

    #[test]
    fn hover_labels_every_kind() {
        let entries = [
            entry(MlKind::Ambiguity, "a", 1, 1),
            entry(MlKind::Assumption, "b", 1, 1),
            entry(MlKind::Note, "c", 1, 1),
            entry(MlKind::NoOp, "d", 1, 1),
        ];
        let refs: Vec<&MlEntry> = entries.iter().collect();

        assert_eq!(
            ml_hover_markdown(&refs),
            "**machine says**\n\n- _ambiguity_ \u{2014} a\n- _assumption_ \u{2014} b\n- _note_ \u{2014} c\n- _no-op_ \u{2014} d"
        );
    }

    #[test]
    fn hover_indents_non_blank_reasoning_and_skips_blank_reasoning() {
        let mut with = entry(MlKind::Note, "m", 1, 1);
        with.reasoning = "because\nof this".to_string();
        let mut blank = entry(MlKind::Note, "n", 1, 1);
        blank.reasoning = "   \n ".to_string();

        assert_eq!(
            ml_hover_markdown(&[&with, &blank]),
            "**machine says**\n\n- _note_ \u{2014} m\n  because\nof this\n- _note_ \u{2014} n"
        );
    }

    #[test]
    fn hover_fences_a_non_blank_suggestion_and_skips_blank_or_missing_ones() {
        let mut with = entry(MlKind::Assumption, "m", 1, 1);
        with.suggestion = Some("let x = 1;".to_string());
        let mut blank = entry(MlKind::Assumption, "n", 1, 1);
        blank.suggestion = Some("  ".to_string());

        assert_eq!(
            ml_hover_markdown(&[&with, &blank]),
            "**machine says**\n\n- _assumption_ \u{2014} m\n```\nlet x = 1;\n```\n- _assumption_ \u{2014} n"
        );
    }

    #[test]
    fn hover_orders_reasoning_before_the_suggestion() {
        let mut both = entry(MlKind::Ambiguity, "m", 1, 1);
        both.reasoning = "why".to_string();
        both.suggestion = Some("fix".to_string());

        assert_eq!(
            ml_hover_markdown(&[&both]),
            "**machine says**\n\n- _ambiguity_ \u{2014} m\n  why\n```\nfix\n```"
        );
    }
}
