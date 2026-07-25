use std::path::Path;

use scanner::{Position as ScanPosition, Span as ScanSpan};
use tower_lsp_server::ls_types::{Position, Range, Uri};

/// The number of UTF-16 code units in `s`, matching a JavaScript `string.length`.
pub fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// Document text split on `\n`, with a single trailing `\r` dropped from each segment.
pub fn split_lines(text: &str) -> Vec<&str> {
    text.split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect()
}

/// A protocol position from a zero-based line and zero-based UTF-16 character.
pub fn position(line: usize, character: usize) -> Position {
    Position {
        line: line as u32,
        character: character as u32,
    }
}

/// A protocol range from zero-based start and end coordinates.
pub fn range(start_line: usize, start_char: usize, end_line: usize, end_char: usize) -> Range {
    Range {
        start: position(start_line, start_char),
        end: position(end_line, end_char),
    }
}

/// The protocol position for a scanner position.
pub fn scan_position(p: ScanPosition) -> Position {
    position(p.line, p.character)
}

/// The protocol range for a scanner span.
pub fn scan_span(span: ScanSpan) -> Range {
    Range {
        start: scan_position(span.start),
        end: scan_position(span.end),
    }
}

/// The `file://` URI for a filesystem path, or `None` when the path cannot be encoded as one.
pub fn uri_for_path(path: &Path) -> Option<Uri> {
    Uri::from_file_path(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_len_counts_bmp_characters_as_one_unit() {
        assert_eq!(utf16_len("hello"), 5);
        assert_eq!(utf16_len(""), 0);
        assert_eq!(utf16_len("café"), 4);
    }

    #[test]
    fn utf16_len_counts_astral_characters_as_two_units() {
        assert_eq!(utf16_len("a\u{1F9D1}b"), 4);
        assert_eq!(utf16_len("\u{1F9D1}"), 2);
    }

    #[test]
    fn split_lines_yields_one_more_segment_than_newlines() {
        assert_eq!(split_lines(""), vec![""]);
        assert_eq!(split_lines("a\nb"), vec!["a", "b"]);
        assert_eq!(split_lines("a\n"), vec!["a", ""]);
        assert_eq!(split_lines("\n\n"), vec!["", "", ""]);
    }

    #[test]
    fn split_lines_drops_a_single_trailing_carriage_return() {
        assert_eq!(split_lines("a\r"), vec!["a"]);
        assert_eq!(split_lines("a\r\nb\r\n"), vec!["a", "b", ""]);
        assert_eq!(split_lines("a\r\r\nb"), vec!["a\r", "b"]);
    }

    #[test]
    fn position_maps_coordinates_to_the_protocol_type() {
        let p = position(3, 7);
        assert_eq!(p.line, 3);
        assert_eq!(p.character, 7);
    }

    #[test]
    fn range_builds_start_and_end_positions() {
        let r = range(1, 2, 3, 4);
        assert_eq!(r.start, position(1, 2));
        assert_eq!(r.end, position(3, 4));
    }

    #[test]
    fn scan_position_maps_the_scanner_position() {
        let p = scan_position(ScanPosition {
            line: 5,
            character: 11,
        });
        assert_eq!(p, position(5, 11));
    }

    #[test]
    fn scan_span_maps_both_ends_of_the_scanner_span() {
        let span = ScanSpan {
            start: ScanPosition {
                line: 2,
                character: 0,
            },
            end: ScanPosition {
                line: 2,
                character: 9,
            },
        };
        assert_eq!(scan_span(span), range(2, 0, 2, 9));
    }

    #[test]
    fn uri_for_path_encodes_an_absolute_path() {
        let uri = uri_for_path(Path::new("/tmp/foo.napl")).expect("absolute path encodes");
        assert_eq!(uri.as_str(), "file:///tmp/foo.napl");
    }

    #[test]
    fn uri_for_path_rejects_a_relative_path() {
        assert!(uri_for_path(Path::new("relative/foo.napl")).is_none());
    }
}
