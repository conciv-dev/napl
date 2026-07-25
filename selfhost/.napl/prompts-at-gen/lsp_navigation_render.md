# CodeLens and definition builders for the language server

This module is the **pure** builder for the navigation layer: it assembles the
CodeLens commands that backlink a generated file to its prompt, and the definition
location for an attribution entry within already-read source. It is pure: no
filesystem access, no process spawning, no global state. Every input is an
already-resolved location, note, or attribution entry, plus already-read code.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and
owned by the toolchain. Leave it alone. Create this module as its own member crate
in a subdirectory named `lsp_navigation_render/`:
`lsp_navigation_render/Cargo.toml` (package name `lsp_navigation_render`) and
`lsp_navigation_render/src/lib.rs`. Touch nothing outside
`lsp_navigation_render/`. Ensure `cargo test` passes from the workspace root before
finishing.

The protocol types come from the `tower-lsp-server` crate (version `0.23`, with
its `proposed` feature enabled), which you may add as a crates.io dependency: its
`ls_types` module provides the `CodeLens`, `Command`, and `Location` types. The
CodeLens command arguments are JSON, built with `serde_json` (version `1`), which
you may also add as a crates.io dependency. Add no other external dependency
beyond the declared sibling crates.

## Builds on other modules of this workspace

Use each declared sibling crate's public API; do not reimplement its types or
logic. Read each one's real public API from its own source rather than assuming a
signature here. The position-to-protocol conversions and the text helpers, the
CodeLens title builder and the drift-lens banner constant, and the attribution
entry type the signatures below name are all provided by declared siblings; take
each from its owning crate. An attribution entry carries, among its fields, a
one-based line range over the generated file with a start line and an end line.

## The lens input

Expose a public struct `LensInput` whose fields are all public: `prompt_basename:
String`, `code_lines_start: usize`, `note: String`, `location: Location`, and
`mech_label: Option<String>`.

## The CodeLens list

Expose `code_lenses(inputs: &[LensInput], drifted: bool) -> Vec<CodeLens>`: build
one CodeLens per input, in order. For each input:

- The semantic title comes from the reverse sibling's CodeLens title builder,
  called with the input's prompt basename, the input's location range start line
  taken as a `usize` plus one (the one-based line the lens points at), and the
  input's note.
- The base title is the mechanical label followed by three spaces followed by the
  semantic title when the input has a mechanical label, and just the semantic title
  when it has none.
- The lens title is the reverse sibling's drift-lens banner constant, then three
  spaces, then the base title, but only for the first lens and only when `drifted`
  is set; every other lens, and every lens when not drifted, uses the base title
  unchanged.
- The lens anchors at the input's code-lines start less one: its range covers that
  anchor line at character zero to the same anchor line at character zero (through
  the conversion sibling's range helper).
- The lens command is titled with the lens title, its command identifier is exactly
  `napl.revealLocation`, and its arguments are a two-element JSON array: first the
  input location's URI as its string form, then the input location's range
  serialized to JSON, falling back to JSON null if that serialization fails.
- The CodeLens carries that range and command and no data.

## The definition location

Expose `entry_location(abs: &Path, entry: &AttributionEntry, code: &str) -> Option<Location>`,
where `AttributionEntry` is the attribution entry type from the schema sibling and
`abs` is used only to build the URI. Split `code` into lines. The end index is the
entry's end line taken as a `usize`, but no larger than the number of code lines
and no smaller than one, then reduced by one. The end character is the UTF-16 length
(via the conversion sibling's length helper) of the code line at that end index, or
zero when the index is past the end. Return a `Location` whose URI is built from
`abs` through the conversion sibling's path-to-URI helper (returning `None` when the
path cannot be encoded) and whose range (through the conversion sibling's range
helper) runs from the entry's start line taken as a `usize` less one, at character
zero, to that end index, at that end character.

## Public surface and comments

`LensInput`, `code_lenses`, and `entry_location` are the public surface. Any
non-ASCII character the generated Rust needs, in runtime code or tests, is written
as a Rust `\u{...}` escape rather than as a literal character.
Documentation appears only as a `///` doc-comment on a public item; where the
workspace convention earns a note, that is the only form it takes. The generated
Rust carries no crate-level or module-level `//!` doc-comment anywhere, and zero
ordinary code comments: no `//` line comments and no `/* */` block comments
anywhere, in runtime code or tests, including no `//!` header on the file. The code
must be self-explanatory; every other explanation of how or why the code works is
omitted rather than written as a comment.
