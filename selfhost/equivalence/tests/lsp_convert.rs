use std::path::Path;

use napl_lsp::convert::{
    position, range, scan_position, scan_span, split_lines, uri_for_path, utf16_len,
};
use scanner::{Position as ScanPosition, Span as ScanSpan};
use tower_lsp_server::ls_types::{Position, Range};

#[test]
fn utf16_len_counts_ascii() {
    assert_eq!(utf16_len("hello"), 5);
}

#[test]
fn utf16_len_of_empty_is_zero() {
    assert_eq!(utf16_len(""), 0);
}

#[test]
fn utf16_len_counts_bmp_char_as_one_unit() {
    assert_eq!(utf16_len("café"), 4);
}

#[test]
fn utf16_len_counts_astral_char_as_two_units() {
    assert_eq!(utf16_len("a\u{1F9D1}b"), 4);
}

#[test]
fn split_lines_splits_on_newline() {
    assert_eq!(split_lines("a\nb\nc"), vec!["a", "b", "c"]);
}

#[test]
fn split_lines_strips_trailing_carriage_return() {
    assert_eq!(split_lines("a\r\nb"), vec!["a", "b"]);
}

#[test]
fn split_lines_strips_carriage_return_on_final_line() {
    assert_eq!(split_lines("a\r"), vec!["a"]);
}

#[test]
fn split_lines_of_empty_yields_one_empty_line() {
    assert_eq!(split_lines(""), vec![""]);
}

#[test]
fn split_lines_keeps_trailing_empty_line() {
    assert_eq!(split_lines("a\n"), vec!["a", ""]);
}

#[test]
fn split_lines_of_single_line_without_newline() {
    assert_eq!(split_lines("x"), vec!["x"]);
}

#[test]
fn position_builds_lsp_position() {
    assert_eq!(
        position(3, 5),
        Position {
            line: 3,
            character: 5,
        }
    );
}

#[test]
fn position_of_zero_origin() {
    assert_eq!(
        position(0, 0),
        Position {
            line: 0,
            character: 0,
        }
    );
}

#[test]
fn range_builds_lsp_range() {
    assert_eq!(
        range(1, 2, 3, 4),
        Range {
            start: Position {
                line: 1,
                character: 2,
            },
            end: Position {
                line: 3,
                character: 4,
            },
        }
    );
}

#[test]
fn scan_position_converts_scanner_position() {
    assert_eq!(
        scan_position(ScanPosition {
            line: 2,
            character: 7,
        }),
        Position {
            line: 2,
            character: 7,
        }
    );
}

#[test]
fn scan_span_converts_scanner_span() {
    assert_eq!(
        scan_span(ScanSpan {
            start: ScanPosition {
                line: 1,
                character: 0,
            },
            end: ScanPosition {
                line: 4,
                character: 9,
            },
        }),
        Range {
            start: Position {
                line: 1,
                character: 0,
            },
            end: Position {
                line: 4,
                character: 9,
            },
        }
    );
}

#[test]
fn uri_for_path_encodes_absolute_path() {
    let uri = uri_for_path(Path::new("/tmp/foo.napl")).unwrap();
    assert_eq!(uri.as_str(), "file:///tmp/foo.napl");
}

#[test]
fn uri_for_path_rejects_relative_path() {
    assert_eq!(uri_for_path(Path::new("relative/foo.napl")), None);
}
