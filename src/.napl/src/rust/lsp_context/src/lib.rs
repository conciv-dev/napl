use std::collections::HashMap;
use std::path::{Path, MAIN_SEPARATOR};

use blame::{first_prompt_diff_line, BlameLine};
use body_lines::{body_line_for_doc_line, prompt_body_lines};
use lsp_convert::{range, split_lines, uri_for_path, utf16_len};
use reverse::{match_prompt_lines, AttributionSource, GeneratedPathInfo, ReverseMatch};
use schemas_frontmatter::parse_frontmatter;
use schemas_map::NaplMap;
use tower_lsp_server::ls_types::Location;

/// A generated file resolved against its workspace: its relative path, its
/// target decomposition, the project map, and the attribution sources that
/// cover it.
#[derive(Debug, Clone)]
pub struct GeneratedContext {
    pub rel_full: String,
    pub info: GeneratedPathInfo,
    pub map: NaplMap,
    pub sources: Vec<AttributionSource>,
}

/// The prompt line a document position sits on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyContext {
    pub module: String,
    pub body_line: u32,
}

/// The blame of a generated file together with the prompt diff of each
/// generation that touched it.
#[derive(Debug, Clone)]
pub struct Mechanical {
    pub blamed: Vec<BlameLine>,
    pub prompt_diff_by_gen: HashMap<i64, String>,
}

/// The path of `path` relative to `root`, in POSIX form.
pub fn rel_to(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace(MAIN_SEPARATOR, "/")
}

/// The prompt module and body-relative line at the zero-based document line
/// `line`, or `None` outside a valid body.
pub fn resolve_body_context(text: &str, line: u32) -> Option<BodyContext> {
    let parsed = parse_frontmatter(text).ok()?;
    let body = prompt_body_lines(text);
    let body_line = body_line_for_doc_line(&body, line as i64)?;
    Some(BodyContext {
        module: parsed.frontmatter.module,
        body_line: body_line as u32,
    })
}

/// The prompt-file location a reverse match points to.
pub fn prompt_location_from_text(abs: &Path, text: &str, m: &ReverseMatch) -> Option<Location> {
    let body = prompt_body_lines(text);
    let (start_doc_line, end_doc_line) = match_prompt_lines(&body, m.prompt_lines);
    let lines = split_lines(text);
    let end_char = lines.get(end_doc_line).map(|line| utf16_len(line)).unwrap_or(0);
    Some(Location {
        uri: uri_for_path(abs)?,
        range: range(start_doc_line, 0, end_doc_line, end_char),
    })
}

/// The "caused by gen" label for the one-based generated line `line1`.
pub fn mechanical_label(mechanical: &Mechanical, line1: usize) -> Option<String> {
    let entry = mechanical.blamed.iter().find(|blamed| blamed.line == line1)?;
    let prompt_diff = mechanical
        .prompt_diff_by_gen
        .get(&entry.gen)
        .map(String::as_str)
        .unwrap_or("");
    let first_line = first_prompt_diff_line(prompt_diff);
    let date = entry
        .timestamp
        .get(..10)
        .unwrap_or(entry.timestamp.as_str())
        .to_string();
    let edit = if first_line.is_empty() {
        "initial generation".to_string()
    } else {
        format!("prompt edit: {first_line}")
    };
    Some(format!(
        "caused by gen #{} \u{00B7} {date} \u{00B7} {edit}",
        entry.gen
    ))
}

/// The Markdown fence language for a file's extension.
pub fn fence_lang(file_path: &str) -> &'static str {
    let ext = file_path
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "ts" | "tsx" => "ts",
        "js" | "jsx" => "js",
        "css" => "css",
        "html" => "html",
        _ => "text",
    }
}

fn is_test_path(path: &str) -> bool {
    let lowered = path.to_lowercase();
    match lowered.rsplit_once(".test.") {
        Some((_, rest)) => !rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphabetic()),
        None => false,
    }
}

/// `files` reordered so implementation files precede test files, stably.
pub fn ordered_files<T, F: Fn(&T) -> &str>(files: Vec<T>, path_of: F) -> Vec<T> {
    let (impls, tests): (Vec<T>, Vec<T>) = files
        .into_iter()
        .partition(|file| !is_test_path(path_of(file)));
    impls.into_iter().chain(tests).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use schemas_line_range::LineRange;

    fn blame_line(line: usize, gen: i64, timestamp: &str) -> BlameLine {
        BlameLine {
            line,
            gen,
            timestamp: timestamp.to_string(),
            module: "m".to_string(),
            text: "code".to_string(),
        }
    }

    fn prompt_text() -> String {
        "---\nmodule: demo\n---\nfirst body line\nsecond body line\n".to_string()
    }

    #[test]
    fn rel_to_strips_the_root_prefix() {
        assert_eq!(
            rel_to(Path::new("/w"), Path::new("/w/src/lib.rs")),
            "src/lib.rs"
        );
    }

    #[test]
    fn rel_to_falls_back_to_the_path_when_it_is_outside_the_root() {
        assert_eq!(rel_to(Path::new("/w"), Path::new("/other/a.ts")), "/other/a.ts");
    }

    #[test]
    fn resolve_body_context_reports_the_module_and_body_line() {
        let ctx = resolve_body_context(&prompt_text(), 4).unwrap();
        assert_eq!(
            ctx,
            BodyContext {
                module: "demo".to_string(),
                body_line: 2,
            }
        );
    }

    #[test]
    fn resolve_body_context_rejects_a_position_above_the_body() {
        assert_eq!(resolve_body_context(&prompt_text(), 1), None);
    }

    #[test]
    fn resolve_body_context_rejects_invalid_frontmatter() {
        assert_eq!(resolve_body_context("no frontmatter here\n", 0), None);
    }

    #[test]
    fn prompt_location_from_text_spans_the_matched_prompt_lines() {
        let m = ReverseMatch {
            module: "demo".to_string(),
            target: "rust".to_string(),
            prompt_file: "demo.napl".to_string(),
            note: String::new(),
            prompt_lines: LineRange::new(1, 2),
            code_lines: LineRange::new(1, 3),
        };
        let loc = prompt_location_from_text(Path::new("/w/demo.napl"), &prompt_text(), &m).unwrap();
        assert_eq!(loc.range.start.line, 3);
        assert_eq!(loc.range.start.character, 0);
        assert_eq!(loc.range.end.line, 4);
        assert_eq!(loc.range.end.character, "second body line".len() as u32);
        assert!(loc.uri.as_str().ends_with("/w/demo.napl"));
    }

    #[test]
    fn prompt_location_from_text_uses_a_zero_end_character_past_the_last_line() {
        let m = ReverseMatch {
            module: "demo".to_string(),
            target: "rust".to_string(),
            prompt_file: "demo.napl".to_string(),
            note: String::new(),
            prompt_lines: LineRange::new(1, 40),
            code_lines: LineRange::new(1, 3),
        };
        let loc = prompt_location_from_text(Path::new("/w/demo.napl"), &prompt_text(), &m).unwrap();
        assert_eq!(loc.range.end.line, 42);
        assert_eq!(loc.range.end.character, 0);
    }

    #[test]
    fn mechanical_label_reads_as_an_initial_generation_without_a_prompt_diff() {
        let mechanical = Mechanical {
            blamed: vec![blame_line(1, 3, "2026-07-25T10:00:00Z")],
            prompt_diff_by_gen: HashMap::new(),
        };
        assert_eq!(
            mechanical_label(&mechanical, 1).unwrap(),
            "caused by gen #3 \u{00B7} 2026-07-25 \u{00B7} initial generation"
        );
    }

    #[test]
    fn mechanical_label_reports_the_first_prompt_diff_line() {
        let mut prompt_diff_by_gen = HashMap::new();
        prompt_diff_by_gen.insert(
            4,
            "--- a\n+++ b\n@@ -1 +1 @@\n-old sentence\n+new sentence\n".to_string(),
        );
        let mechanical = Mechanical {
            blamed: vec![blame_line(7, 4, "2026-01-02T03:04:05Z")],
            prompt_diff_by_gen,
        };
        assert_eq!(
            mechanical_label(&mechanical, 7).unwrap(),
            "caused by gen #4 \u{00B7} 2026-01-02 \u{00B7} prompt edit: new sentence"
        );
    }

    #[test]
    fn mechanical_label_keeps_a_short_timestamp_whole() {
        let mechanical = Mechanical {
            blamed: vec![blame_line(2, 1, "2026-07")],
            prompt_diff_by_gen: HashMap::new(),
        };
        assert_eq!(
            mechanical_label(&mechanical, 2).unwrap(),
            "caused by gen #1 \u{00B7} 2026-07 \u{00B7} initial generation"
        );
    }

    #[test]
    fn mechanical_label_keeps_a_timestamp_whole_when_ten_bytes_splits_a_character() {
        let mechanical = Mechanical {
            blamed: vec![blame_line(2, 1, "2026-07-2\u{00E9}5")],
            prompt_diff_by_gen: HashMap::new(),
        };
        assert_eq!(
            mechanical_label(&mechanical, 2).unwrap(),
            "caused by gen #1 \u{00B7} 2026-07-2\u{00E9}5 \u{00B7} initial generation"
        );
    }

    #[test]
    fn mechanical_label_is_none_for_an_unblamed_line() {
        let mechanical = Mechanical {
            blamed: vec![blame_line(1, 3, "2026-07-25T10:00:00Z")],
            prompt_diff_by_gen: HashMap::new(),
        };
        assert_eq!(mechanical_label(&mechanical, 9), None);
    }

    #[test]
    fn fence_lang_maps_known_extensions_case_insensitively() {
        assert_eq!(fence_lang("a/b.ts"), "ts");
        assert_eq!(fence_lang("a/b.TSX"), "ts");
        assert_eq!(fence_lang("a/b.js"), "js");
        assert_eq!(fence_lang("a/b.Jsx"), "js");
        assert_eq!(fence_lang("a/b.css"), "css");
        assert_eq!(fence_lang("a/b.HTML"), "html");
    }

    #[test]
    fn fence_lang_falls_back_to_text() {
        assert_eq!(fence_lang("a/b.rs"), "text");
        assert_eq!(fence_lang("Makefile"), "text");
    }

    #[test]
    fn ordered_files_puts_implementations_first_and_is_stable() {
        let files = vec!["a.test.ts", "b.ts", "c.test.tsx", "d.ts"];
        assert_eq!(
            ordered_files(files, |f| f),
            vec!["b.ts", "d.ts", "a.test.ts", "c.test.tsx"]
        );
    }

    #[test]
    fn ordered_files_treats_non_alphabetic_suffixes_as_implementations() {
        let files = vec!["a.test.", "b.test.ts", "c.test.t2s"];
        assert_eq!(
            ordered_files(files, |f| f),
            vec!["a.test.", "c.test.t2s", "b.test.ts"]
        );
    }
}
