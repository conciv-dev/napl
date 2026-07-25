//! Pure builders for the navigation layer: assembling CodeLens commands from
//! resolved prompt locations and drift state, and building a definition
//! [`Location`] from an attribution entry and its already-read source. No
//! filesystem access.

use std::path::Path;

use tower_lsp_server::ls_types::{CodeLens, Command, Location};

use napl_core::reverse::{code_lens_title, DRIFT_LENS_PREFIX};
use napl_core::schemas::AttributionEntry;

use crate::convert::{range, split_lines, uri_for_path, utf16_len};

/// One resolved reverse match ready to become a CodeLens.
pub struct LensInput {
    pub prompt_basename: String,
    pub code_lines_start: usize,
    pub note: String,
    pub location: Location,
    pub mech_label: Option<String>,
}

/// Build the CodeLens list for a generated file. The first lens carries the
/// drift banner when `drifted` is set, matching the TS LSP.
#[must_use]
pub fn code_lenses(inputs: &[LensInput], drifted: bool) -> Vec<CodeLens> {
    let mut lenses = Vec::new();
    let mut drift_applied = false;
    for input in inputs {
        let semantic = code_lens_title(
            &input.prompt_basename,
            input.location.range.start.line as usize + 1,
            &input.note,
        );
        let base = match &input.mech_label {
            Some(label) => format!("{label}   {semantic}"),
            None => semantic,
        };
        let title = if drifted && !drift_applied {
            format!("{DRIFT_LENS_PREFIX}   {base}")
        } else {
            base
        };
        if drifted {
            drift_applied = true;
        }
        let anchor = input.code_lines_start - 1;
        let arguments = vec![
            serde_json::Value::String(input.location.uri.as_str().to_string()),
            serde_json::to_value(input.location.range).unwrap_or(serde_json::Value::Null),
        ];
        lenses.push(CodeLens {
            range: range(anchor, 0, anchor, 0),
            command: Some(Command {
                title,
                command: "napl.revealLocation".to_string(),
                arguments: Some(arguments),
            }),
            data: None,
        });
    }
    lenses
}

/// The definition [`Location`] for an attribution entry within `code`, or `None`
/// when `abs` cannot be encoded as a URI. `abs` is used only to build the URI.
#[must_use]
pub fn entry_location(abs: &Path, entry: &AttributionEntry, code: &str) -> Option<Location> {
    let code_lines = split_lines(code);
    let end_index = (entry.lines.end as usize).min(code_lines.len()).max(1) - 1;
    let end_char = code_lines.get(end_index).map_or(0, |line| utf16_len(line));
    Some(Location {
        uri: uri_for_path(abs)?,
        range: range(entry.lines.start as usize - 1, 0, end_index, end_char),
    })
}
