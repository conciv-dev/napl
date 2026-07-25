use std::collections::HashMap;
use std::path::Path;

use napl_lsp::context::{
    fence_lang, mechanical_label, ordered_files, prompt_location_from_text, resolve_body_context,
    Mechanical,
};

use blame::BlameLine;
use reverse::ReverseMatch;
use schemas_line_range::LineRange;
use tower_lsp_server::ls_types::{Position, Range};

const RAW: &str = "---\nmodule: greeting\ntargets: [typescript]\n---\nGreet a user.\n\nThe greet function takes a name.\n";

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

fn reverse_match(start: u32, end: u32) -> ReverseMatch {
    ReverseMatch {
        module: "greeting".to_string(),
        target: "typescript".to_string(),
        prompt_file: "examples/greeting.napl".to_string(),
        note: "greet function signature".to_string(),
        prompt_lines: LineRange::new(start, end),
        code_lines: LineRange::new(1, 1),
    }
}

#[test]
fn rel_to_strips_root_prefix() {
    assert_eq!(
        napl_lsp::context::rel_to(Path::new("/root"), Path::new("/root/examples/greeting.napl")),
        "examples/greeting.napl"
    );
}

#[test]
fn rel_to_handles_nested_path() {
    assert_eq!(
        napl_lsp::context::rel_to(Path::new("/root"), Path::new("/root/a/b/c.ts")),
        "a/b/c.ts"
    );
}

#[test]
fn rel_to_returns_full_path_when_not_under_root() {
    assert_eq!(
        napl_lsp::context::rel_to(Path::new("/root"), Path::new("/other/x.ts")),
        "/other/x.ts"
    );
}

#[test]
fn resolve_body_context_maps_doc_line_to_body_line() {
    let context = resolve_body_context(RAW, 6).unwrap();
    assert_eq!(context.module, "greeting");
    assert_eq!(context.body_line, 3);
}

#[test]
fn resolve_body_context_none_on_closing_delimiter_line() {
    assert!(resolve_body_context(RAW, 3).is_none());
}

#[test]
fn resolve_body_context_none_past_body() {
    assert!(resolve_body_context(RAW, 100).is_none());
}

#[test]
fn resolve_body_context_none_on_invalid_frontmatter() {
    assert!(resolve_body_context("no frontmatter here\n", 0).is_none());
}

#[test]
fn prompt_location_from_text_points_at_prompt_span() {
    let location =
        prompt_location_from_text(Path::new("/root/examples/greeting.napl"), RAW, &reverse_match(3, 3))
            .unwrap();
    assert_eq!(location.uri.as_str(), "file:///root/examples/greeting.napl");
    assert_eq!(location.range, range(6, 0, 6, 32));
}

#[test]
fn prompt_location_from_text_falls_back_to_zero_end_char_past_document() {
    let location =
        prompt_location_from_text(Path::new("/root/examples/greeting.napl"), RAW, &reverse_match(10, 10))
            .unwrap();
    assert_eq!(location.range, range(13, 0, 13, 0));
}

#[test]
fn prompt_location_from_text_none_for_relative_path() {
    assert!(prompt_location_from_text(Path::new("relative.napl"), RAW, &reverse_match(3, 3)).is_none());
}

fn blame_line(line: usize, gen: i64, timestamp: &str) -> BlameLine {
    BlameLine {
        line,
        gen,
        timestamp: timestamp.to_string(),
        module: "greeting".to_string(),
        text: "code".to_string(),
    }
}

#[test]
fn mechanical_label_reports_initial_generation_for_empty_diff() {
    let mechanical = Mechanical {
        blamed: vec![blame_line(1, 3, "2026-07-25T12:00:00Z")],
        prompt_diff_by_gen: HashMap::new(),
    };
    assert_eq!(
        mechanical_label(&mechanical, 1),
        Some("caused by gen #3 · 2026-07-25 · initial generation".to_string())
    );
}

#[test]
fn mechanical_label_reports_prompt_edit_from_diff() {
    let mut prompt_diff_by_gen = HashMap::new();
    prompt_diff_by_gen.insert(3, "@@ -1 +1 @@\n-old line\n+new line\n".to_string());
    let mechanical = Mechanical {
        blamed: vec![blame_line(1, 3, "2026-07-25T12:00:00Z")],
        prompt_diff_by_gen,
    };
    assert_eq!(
        mechanical_label(&mechanical, 1),
        Some("caused by gen #3 · 2026-07-25 · prompt edit: new line".to_string())
    );
}

#[test]
fn mechanical_label_none_when_line_unblamed() {
    let mechanical = Mechanical {
        blamed: vec![blame_line(1, 3, "2026-07-25T12:00:00Z")],
        prompt_diff_by_gen: HashMap::new(),
    };
    assert_eq!(mechanical_label(&mechanical, 2), None);
}

#[test]
fn mechanical_label_uses_whole_timestamp_when_short() {
    let mechanical = Mechanical {
        blamed: vec![blame_line(1, 3, "2026")],
        prompt_diff_by_gen: HashMap::new(),
    };
    assert_eq!(
        mechanical_label(&mechanical, 1),
        Some("caused by gen #3 · 2026 · initial generation".to_string())
    );
}

#[test]
fn fence_lang_maps_known_extensions() {
    assert_eq!(fence_lang("greeting.ts"), "ts");
    assert_eq!(fence_lang("greeting.tsx"), "ts");
    assert_eq!(fence_lang("greeting.js"), "js");
    assert_eq!(fence_lang("greeting.jsx"), "js");
    assert_eq!(fence_lang("styles.css"), "css");
    assert_eq!(fence_lang("index.html"), "html");
}

#[test]
fn fence_lang_defaults_to_text() {
    assert_eq!(fence_lang("main.rs"), "text");
    assert_eq!(fence_lang("Makefile"), "text");
}

#[test]
fn fence_lang_lowercases_extension() {
    assert_eq!(fence_lang("GREETING.TS"), "ts");
}

#[test]
fn ordered_files_partitions_impl_before_test_stably() {
    let files = vec!["a.ts", "b.test.ts", "c.ts", "d.test.tsx"];
    assert_eq!(
        ordered_files(files, |f| f),
        vec!["a.ts", "c.ts", "b.test.ts", "d.test.tsx"]
    );
}

#[test]
fn ordered_files_treats_non_alphabetic_test_extension_as_impl() {
    let files = vec!["impl.ts", "thing.test.ts", "weird.test.123", "also.ts"];
    assert_eq!(
        ordered_files(files, |f| f),
        vec!["impl.ts", "weird.test.123", "also.ts", "thing.test.ts"]
    );
}

#[test]
fn ordered_files_empty_stays_empty() {
    let files: Vec<&str> = Vec::new();
    assert_eq!(ordered_files(files, |f| f), Vec::<&str>::new());
}
