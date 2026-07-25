use std::path::Path;

use napl_lsp::convert::uri_for_path;
use napl_lsp::navigation_render::{code_lenses, entry_location, LensInput};

use schemas_attribution::AttributionEntry;
use schemas_line_range::LineRange;
use tower_lsp_server::ls_types::{CodeLens, Command, Location, Position, Range};

const ABS: &str = "/root/examples/greeting.napl";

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

fn location(range: Range) -> Location {
    Location {
        uri: uri_for_path(Path::new(ABS)).unwrap(),
        range,
    }
}

fn lens_input(note: &str, code_lines_start: usize, mech_label: Option<String>) -> LensInput {
    LensInput {
        prompt_basename: "greeting.napl".to_string(),
        code_lines_start,
        note: note.to_string(),
        location: location(range(6, 0, 6, 32)),
        mech_label,
    }
}

fn expected_arguments() -> Vec<serde_json::Value> {
    vec![
        serde_json::Value::String(format!("file://{ABS}")),
        serde_json::to_value(range(6, 0, 6, 32)).unwrap(),
    ]
}

#[test]
fn code_lenses_builds_reveal_location_command() {
    let lenses = code_lenses(&[lens_input("greet function signature", 1, None)], false);
    assert_eq!(
        lenses,
        vec![CodeLens {
            range: range(0, 0, 0, 0),
            command: Some(Command {
                title: "⇠ greeting.napl:7 — greet function signature".to_string(),
                command: "napl.revealLocation".to_string(),
                arguments: Some(expected_arguments()),
            }),
            data: None,
        }]
    );
}

#[test]
fn code_lenses_omits_note_when_empty() {
    let lenses = code_lenses(&[lens_input("", 1, None)], false);
    assert_eq!(
        lenses[0].command.as_ref().unwrap().title,
        "⇠ greeting.napl:7"
    );
}

#[test]
fn code_lenses_prefixes_mechanical_label() {
    let lenses = code_lenses(
        &[lens_input(
            "greet function signature",
            1,
            Some("caused by gen #3 · 2026-07-25 · initial generation".to_string()),
        )],
        false,
    );
    assert_eq!(
        lenses[0].command.as_ref().unwrap().title,
        "caused by gen #3 · 2026-07-25 · initial generation   ⇠ greeting.napl:7 — greet function signature"
    );
}

#[test]
fn code_lenses_prefixes_drift_banner_on_first_lens_only() {
    let lenses = code_lenses(
        &[
            lens_input("first", 1, None),
            lens_input("second", 4, None),
        ],
        true,
    );
    assert_eq!(
        lenses[0].command.as_ref().unwrap().title,
        "DRIFT — edits here are not reflected in any prompt   ⇠ greeting.napl:7 — first"
    );
    assert_eq!(
        lenses[1].command.as_ref().unwrap().title,
        "⇠ greeting.napl:7 — second"
    );
}

#[test]
fn code_lenses_anchors_at_code_lines_start_minus_one() {
    let lenses = code_lenses(&[lens_input("note", 5, None)], false);
    assert_eq!(lenses[0].range, range(4, 0, 4, 0));
}

#[test]
fn code_lenses_empty_for_no_inputs() {
    assert_eq!(code_lenses(&[], false), Vec::new());
}

fn entry(prompt_lines: (u32, u32), file: &str, lines: (u32, u32), note: &str) -> AttributionEntry {
    AttributionEntry {
        prompt_lines: LineRange::new(prompt_lines.0, prompt_lines.1),
        file: file.to_string(),
        lines: LineRange::new(lines.0, lines.1),
        note: note.to_string(),
    }
}

#[test]
fn entry_location_maps_single_line_entry() {
    let location = entry_location(
        Path::new("/root/greeting.ts"),
        &entry((3, 3), "src/greeting.ts", (1, 1), "greet function signature"),
        "export const greet = 1;\n",
    )
    .unwrap();
    assert_eq!(location.uri.as_str(), "file:///root/greeting.ts");
    assert_eq!(location.range, range(0, 0, 0, 23));
}

#[test]
fn entry_location_maps_multi_line_entry() {
    let code = "line one\nline two\nline three\nline four\n";
    let location = entry_location(
        Path::new("/root/greeting.ts"),
        &entry((3, 5), "src/greeting.ts", (1, 3), "block"),
        code,
    )
    .unwrap();
    assert_eq!(location.range, range(0, 0, 2, 10));
}

#[test]
fn entry_location_clamps_end_beyond_code() {
    let location = entry_location(
        Path::new("/root/greeting.ts"),
        &entry((3, 3), "src/greeting.ts", (1, 10), "runaway"),
        "first line\nsecond line",
    )
    .unwrap();
    assert_eq!(location.range, range(0, 0, 1, 11));
}

#[test]
fn entry_location_none_for_relative_path() {
    assert!(entry_location(
        Path::new("relative.ts"),
        &entry((3, 3), "src/greeting.ts", (1, 1), "n"),
        "code\n"
    )
    .is_none());
}
