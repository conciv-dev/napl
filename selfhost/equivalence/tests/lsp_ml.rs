use napl_lsp::ml::{ml_diagnostics, ml_hover_markdown, ml_severity};
use schemas_ml::{validate_ml, MlEntry, MlKind};
use serde_json::json;
use tower_lsp_server::ls_types::{Diagnostic, DiagnosticSeverity, Position, Range};

#[test]
fn maps_each_kind_to_intended_severity() {
    assert_eq!(ml_severity(MlKind::Ambiguity), DiagnosticSeverity::ERROR);
    assert_eq!(ml_severity(MlKind::Assumption), DiagnosticSeverity::WARNING);
    assert_eq!(ml_severity(MlKind::NoOp), DiagnosticSeverity::WARNING);
    assert_eq!(ml_severity(MlKind::Note), DiagnosticSeverity::INFORMATION);
}

#[test]
fn places_diagnostics_converting_body_relative_lines() {
    let ml = validate_ml(json!({
        "module": "todo-app",
        "target": "react",
        "entries": [
            { "promptLines": [3, 3], "kind": "ambiguity", "message": "vague phrase", "reasoning": "r" },
            { "promptLines": [1, 2], "kind": "assumption", "message": "assumed default" }
        ]
    }))
    .unwrap();
    let doc_lines = vec![
        "---",
        "module: x",
        "---",
        "body line 1",
        "body line 2",
        "body line 3",
    ];
    let diagnostics = ml_diagnostics(&ml, 3, &doc_lines);
    assert_eq!(diagnostics[0].severity, Some(DiagnosticSeverity::ERROR));
    assert_eq!(diagnostics[0].source.as_deref(), Some("napl-mapl"));
    assert_eq!(diagnostics[0].message, "vague phrase");
    assert_eq!(diagnostics[0].range.start.line, 5);
    assert_eq!(diagnostics[0].range.end.line, 5);
    assert_eq!(diagnostics[0].range.end.character, "body line 3".len() as u32);
    assert_eq!(diagnostics[1].severity, Some(DiagnosticSeverity::WARNING));
    assert_eq!(diagnostics[1].range.start.line, 3);
    assert_eq!(diagnostics[1].range.end.line, 4);
}

#[test]
fn renders_machine_says_section() {
    let ml = validate_ml(json!({
        "module": "m", "target": "react",
        "entries": [
            { "promptLines": [1, 1], "kind": "ambiguity", "message": "odd literal", "reasoning": "why it is odd", "suggestion": "reword to X" }
        ]
    }))
    .unwrap();
    let refs: Vec<&MlEntry> = ml.entries.iter().collect();
    let md = ml_hover_markdown(&refs);
    assert!(md.contains("**machine says**"));
    assert!(md.contains("_ambiguity_ — odd literal"));
    assert!(md.contains("why it is odd"));
    assert!(md.contains("```\nreword to X\n```"));
}

#[test]
fn omits_suggestion_fence_when_absent() {
    let ml = validate_ml(json!({
        "module": "m", "target": "react",
        "entries": [{ "promptLines": [1, 1], "kind": "note", "message": "m", "reasoning": "" }]
    }))
    .unwrap();
    let refs: Vec<&MlEntry> = ml.entries.iter().collect();
    let md = ml_hover_markdown(&refs);
    assert!(md.contains("_note_ — m"));
    assert!(!md.contains("```"));
}

fn diagnostic(range: Range, severity: DiagnosticSeverity, message: &str) -> Diagnostic {
    Diagnostic {
        range,
        severity: Some(severity),
        message: message.to_string(),
        source: Some("napl-mapl".to_string()),
        ..Diagnostic::default()
    }
}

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

#[test]
fn ml_diagnostics_full_golden() {
    let ml = validate_ml(json!({
        "module": "todo-app",
        "target": "react",
        "entries": [
            { "promptLines": [3, 3], "kind": "ambiguity", "message": "vague phrase", "reasoning": "r" },
            { "promptLines": [1, 2], "kind": "assumption", "message": "assumed default" }
        ]
    }))
    .unwrap();
    let doc_lines = vec![
        "---",
        "module: x",
        "---",
        "body line 1",
        "body line 2",
        "body line 3",
    ];
    let diagnostics = ml_diagnostics(&ml, 3, &doc_lines);
    assert_eq!(
        diagnostics,
        vec![
            diagnostic(range(5, 0, 5, 11), DiagnosticSeverity::ERROR, "vague phrase"),
            diagnostic(
                range(3, 0, 4, 11),
                DiagnosticSeverity::WARNING,
                "assumed default"
            ),
        ]
    );
}

#[test]
fn ml_diagnostics_uses_fallback_end_char_past_document() {
    let ml = validate_ml(json!({
        "module": "m", "target": "react",
        "entries": [{ "promptLines": [1, 1], "kind": "note", "message": "past end" }]
    }))
    .unwrap();
    let doc_lines = vec!["only line"];
    let diagnostics = ml_diagnostics(&ml, 10, &doc_lines);
    assert_eq!(
        diagnostics,
        vec![diagnostic(
            range(10, 0, 10, 200),
            DiagnosticSeverity::INFORMATION,
            "past end"
        )]
    );
}

#[test]
fn ml_diagnostics_empty_when_no_entries() {
    let ml = validate_ml(json!({ "module": "m", "target": "react", "entries": [] })).unwrap();
    let diagnostics = ml_diagnostics(&ml, 3, &["a", "b"]);
    assert!(diagnostics.is_empty());
}

#[test]
fn ml_hover_markdown_full_golden_with_reasoning_and_suggestion() {
    let ml = validate_ml(json!({
        "module": "m", "target": "react",
        "entries": [
            { "promptLines": [1, 1], "kind": "ambiguity", "message": "odd literal", "reasoning": "why it is odd", "suggestion": "reword to X" }
        ]
    }))
    .unwrap();
    let refs: Vec<&MlEntry> = ml.entries.iter().collect();
    assert_eq!(
        ml_hover_markdown(&refs),
        "**machine says**\n\n- _ambiguity_ — odd literal\n  why it is odd\n```\nreword to X\n```"
    );
}

#[test]
fn ml_hover_markdown_full_golden_without_reasoning_or_suggestion() {
    let ml = validate_ml(json!({
        "module": "m", "target": "react",
        "entries": [{ "promptLines": [1, 1], "kind": "note", "message": "m", "reasoning": "" }]
    }))
    .unwrap();
    let refs: Vec<&MlEntry> = ml.entries.iter().collect();
    assert_eq!(ml_hover_markdown(&refs), "**machine says**\n\n- _note_ — m");
}

#[test]
fn ml_hover_markdown_full_golden_multiple_entries() {
    let ml = validate_ml(json!({
        "module": "m", "target": "react",
        "entries": [
            { "promptLines": [1, 1], "kind": "assumption", "message": "assumed default", "reasoning": "no value given" },
            { "promptLines": [2, 2], "kind": "no-op", "message": "did nothing" }
        ]
    }))
    .unwrap();
    let refs: Vec<&MlEntry> = ml.entries.iter().collect();
    assert_eq!(
        ml_hover_markdown(&refs),
        "**machine says**\n\n- _assumption_ — assumed default\n  no value given\n- _no-op_ — did nothing"
    );
}

#[test]
fn ml_hover_markdown_header_only_for_empty_entries() {
    let refs: Vec<&MlEntry> = Vec::new();
    assert_eq!(ml_hover_markdown(&refs), "**machine says**\n");
}

#[test]
fn ml_hover_markdown_skips_blank_suggestion() {
    let ml = validate_ml(json!({
        "module": "m", "target": "react",
        "entries": [{ "promptLines": [1, 1], "kind": "note", "message": "m", "reasoning": "", "suggestion": "   " }]
    }))
    .unwrap();
    let refs: Vec<&MlEntry> = ml.entries.iter().collect();
    assert_eq!(ml_hover_markdown(&refs), "**machine says**\n\n- _note_ — m");
}
