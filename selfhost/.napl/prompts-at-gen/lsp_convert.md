# Position, range, and URI conversions for the language server

This module is the **pure** conversion core between NAPL's internal position model
and the Language Server Protocol's own types, plus two small text helpers. It is
pure: no filesystem access, no process spawning, no global state. NAPL positions
are already zero-based and measured in UTF-16 code units, which is exactly what the
protocol expects, so every conversion here is a direct structural mapping with no
arithmetic on the coordinates.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned
by the toolchain. Leave it alone. Create this module as its own member crate in a
subdirectory named `lsp_convert/`: `lsp_convert/Cargo.toml` (package name
`lsp_convert`) and `lsp_convert/src/lib.rs`. Touch nothing outside `lsp_convert/`.
Ensure `cargo test` passes from the workspace root before finishing.

The protocol types come from the `tower-lsp-server` crate (version `0.23`, with its
`proposed` feature enabled), which you may add as a crates.io dependency: its
`ls_types` module provides the `Position`, `Range`, and `Uri` types this module
produces. Add no other external dependency. The internal position types come from
the declared `scanner` sibling dependency; use its public API and do not reimplement
its types.

## The two text helpers

### `utf16_len(s: &str) -> usize`

The number of UTF-16 code units in `s`, matching a JavaScript `string.length`. A
character in the Basic Multilingual Plane counts as one unit; a character outside it
(an astral character, encoded as a surrogate pair) counts as two. `"hello"` is `5`,
the empty string is `0`, `"café"` is `4`, and `"a\u{1F9D1}b"` is `4` (the middle
astral character contributes two units).

### `split_lines(text: &str) -> Vec<&str>`

Split the document text into lines on the newline character, and drop a single
trailing carriage return from each resulting segment so that Windows line endings
collapse cleanly. The returned slices borrow from `text`. Splitting is on `\n` only,
so a document with `N` newlines yields `N + 1` segments: the empty string yields one
empty line, a string ending in a newline keeps a trailing empty final line, and a
lone `"a\r"` yields a single `"a"`.

## The position conversions

The protocol `Position` carries a zero-based `line` and a zero-based UTF-16
`character`, both 32-bit unsigned integers. The functions here accept `usize`
coordinates and produce the protocol type.

### `position(line: usize, character: usize) -> Position`

Build a protocol `Position` from a zero-based line and a zero-based UTF-16 character,
converting each coordinate to the 32-bit field.

### `range(start_line: usize, start_char: usize, end_line: usize, end_char: usize) -> Range`

Build a protocol `Range` whose `start` is `position(start_line, start_char)` and
whose `end` is `position(end_line, end_char)`.

### `scan_position(p: ScanPosition) -> Position`

Convert a scanner position (the `scanner` crate's `Position`, whose `line` and
`character` are `usize`) into a protocol `Position` by mapping its two coordinates
through `position`.

### `scan_span(span: ScanSpan) -> Range`

Convert a scanner span (the `scanner` crate's `Span`, a `start` and an `end` scanner
position) into a protocol `Range` whose `start` is `scan_position(span.start)` and
whose `end` is `scan_position(span.end)`.

## The path conversion

### `uri_for_path(path: &Path) -> Option<Uri>`

The `file://` URI for a filesystem path, or `None` when the path cannot be encoded as
one. Absolute paths encode: `/tmp/foo.napl` becomes the URI whose string form is
exactly `file:///tmp/foo.napl`. A relative path such as `relative/foo.napl` cannot be
encoded and yields `None`. Obtain this from the protocol `Uri` type's construction
from a filesystem path; do not build the URI string by hand.

## Public surface and comments

Every function above is public. Where the workspace convention earns a note, it is a
`///` doc-comment on a public item only. The generated Rust carries zero ordinary
code comments: no `//` line comments and no `/* */` block comments anywhere, in
runtime code or tests. The code must be self-explanatory; every other explanation of
how or why the code works is omitted rather than written as a comment.
