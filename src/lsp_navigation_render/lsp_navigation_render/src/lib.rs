use std::path::Path;

use lsp_convert::{range, split_lines, uri_for_path, utf16_len};
use reverse::{code_lens_title, DRIFT_LENS_PREFIX};
use schemas_attribution::AttributionEntry;
use tower_lsp_server::ls_types::{CodeLens, Command, Location};

/// One resolved backlink from a generated file to the prompt sentence that produced it.
pub struct LensInput {
    pub prompt_basename: String,
    pub code_lines_start: usize,
    pub note: String,
    pub location: Location,
    pub mech_label: Option<String>,
}

/// The CodeLens backlinks for the given inputs, banner-prefixed on the first lens when drifted.
pub fn code_lenses(inputs: &[LensInput], drifted: bool) -> Vec<CodeLens> {
    inputs
        .iter()
        .enumerate()
        .map(|(index, input)| {
            let semantic = code_lens_title(
                &input.prompt_basename,
                input.location.range.start.line as usize + 1,
                &input.note,
            );
            let base = match &input.mech_label {
                Some(label) => format!("{label}   {semantic}"),
                None => semantic,
            };
            let title = if drifted && index == 0 {
                format!("{DRIFT_LENS_PREFIX}   {base}")
            } else {
                base
            };
            let anchor = input.code_lines_start - 1;
            let lens_range = range(anchor, 0, anchor, 0);
            let arguments = vec![
                serde_json::Value::String(input.location.uri.as_str().to_string()),
                serde_json::to_value(input.location.range).unwrap_or(serde_json::Value::Null),
            ];
            CodeLens {
                range: lens_range,
                command: Some(Command {
                    title,
                    command: "napl.revealLocation".to_string(),
                    arguments: Some(arguments),
                }),
                data: None,
            }
        })
        .collect()
}

/// The definition location an attribution entry points at within `code`.
pub fn entry_location(abs: &Path, entry: &AttributionEntry, code: &str) -> Option<Location> {
    let lines = split_lines(code);
    let end_index = (entry.lines.end as usize).min(lines.len()).max(1) - 1;
    let end_char = lines.get(end_index).map(|line| utf16_len(line)).unwrap_or(0);
    Some(Location {
        uri: uri_for_path(abs)?,
        range: range(entry.lines.start as usize - 1, 0, end_index, end_char),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower_lsp_server::ls_types::Uri;

    fn uri(path: &str) -> Uri {
        uri_for_path(Path::new(path)).expect("uri")
    }

    fn input(start_line: usize, code_lines_start: usize, mech: Option<&str>) -> LensInput {
        LensInput {
            prompt_basename: "demo.napl".to_string(),
            code_lines_start,
            note: "the note".to_string(),
            location: Location {
                uri: uri("/tmp/demo.napl"),
                range: range(start_line, 0, start_line, 4),
            },
            mech_label: mech.map(str::to_string),
        }
    }

    fn entry(start: u32, end: u32) -> AttributionEntry {
        serde_json::from_value(serde_json::json!({
            "promptLines": [1, 2],
            "file": "demo.rs",
            "lines": [start, end],
        }))
        .expect("attribution entry")
    }

    #[test]
    fn code_lenses_is_empty_for_no_inputs() {
        assert!(code_lenses(&[], true).is_empty());
    }

    #[test]
    fn lens_title_uses_the_one_based_location_line() {
        let lenses = code_lenses(&[input(11, 3, None)], false);
        let command = lenses[0].command.as_ref().expect("command");
        assert_eq!(command.title, code_lens_title("demo.napl", 12, "the note"));
    }

    #[test]
    fn mechanical_label_precedes_the_semantic_title() {
        let lenses = code_lenses(&[input(0, 1, Some("mech"))], false);
        let command = lenses[0].command.as_ref().expect("command");
        assert_eq!(
            command.title,
            format!("mech   {}", code_lens_title("demo.napl", 1, "the note"))
        );
    }

    #[test]
    fn drift_banner_prefixes_only_the_first_lens() {
        let lenses = code_lenses(&[input(0, 1, None), input(5, 9, None)], true);
        let first = lenses[0].command.as_ref().expect("command");
        let second = lenses[1].command.as_ref().expect("command");
        assert_eq!(
            first.title,
            format!(
                "{DRIFT_LENS_PREFIX}   {}",
                code_lens_title("demo.napl", 1, "the note")
            )
        );
        assert_eq!(second.title, code_lens_title("demo.napl", 6, "the note"));
    }

    #[test]
    fn drift_banner_is_absent_when_not_drifted() {
        let lenses = code_lenses(&[input(0, 1, None)], false);
        let command = lenses[0].command.as_ref().expect("command");
        assert!(!command.title.starts_with(DRIFT_LENS_PREFIX));
    }

    #[test]
    fn lens_anchors_one_line_above_the_code_start() {
        let lenses = code_lenses(&[input(0, 7, None)], false);
        assert_eq!(lenses[0].range, range(6, 0, 6, 0));
        assert!(lenses[0].data.is_none());
    }

    #[test]
    fn lens_command_carries_the_uri_and_range_arguments() {
        let lenses = code_lenses(&[input(3, 1, None)], false);
        let command = lenses[0].command.as_ref().expect("command");
        assert_eq!(command.command, "napl.revealLocation");
        let arguments = command.arguments.as_ref().expect("arguments");
        assert_eq!(arguments.len(), 2);
        assert_eq!(
            arguments[0],
            serde_json::Value::String(uri("/tmp/demo.napl").as_str().to_string())
        );
        assert_eq!(
            arguments[1],
            serde_json::to_value(range(3, 0, 3, 4)).expect("range json")
        );
    }

    #[test]
    fn one_lens_is_built_per_input_in_order() {
        let lenses = code_lenses(&[input(0, 1, None), input(1, 2, None), input(2, 3, None)], false);
        assert_eq!(lenses.len(), 3);
        assert_eq!(lenses[1].range, range(1, 0, 1, 0));
        assert_eq!(lenses[2].range, range(2, 0, 2, 0));
    }

    #[test]
    fn entry_location_spans_to_the_end_of_the_last_line() {
        let location =
            entry_location(Path::new("/tmp/demo.rs"), &entry(2, 3), "one\ntwo\nthree\n").expect("location");
        assert_eq!(location.uri, uri("/tmp/demo.rs"));
        assert_eq!(location.range, range(1, 0, 2, 5));
    }

    #[test]
    fn entry_end_line_is_clamped_to_the_code_length() {
        let location =
            entry_location(Path::new("/tmp/demo.rs"), &entry(1, 99), "one\ntwo").expect("location");
        assert_eq!(location.range, range(0, 0, 1, 3));
    }

    #[test]
    fn entry_end_character_is_zero_for_empty_code() {
        let location =
            entry_location(Path::new("/tmp/demo.rs"), &entry(1, 1), "").expect("location");
        assert_eq!(location.range, range(0, 0, 0, 0));
    }

    #[test]
    fn entry_end_character_counts_utf16_units() {
        let location =
            entry_location(Path::new("/tmp/demo.rs"), &entry(1, 1), "\u{1D11E}ab").expect("location");
        assert_eq!(location.range, range(0, 0, 0, 4));
    }

    #[test]
    fn entry_location_is_none_for_a_relative_path() {
        assert!(entry_location(Path::new("demo.rs"), &entry(1, 1), "one").is_none());
    }
}
