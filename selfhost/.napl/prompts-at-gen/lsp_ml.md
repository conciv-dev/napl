# Machine-layer diagnostics and hover for the language server

This module is the **pure** renderer that turns a prompt's machine layer (its
`.mapl` entries: the ambiguities, assumptions, no-ops, and notes a generation
recorded) into editor diagnostics and a hover section. It is pure: no filesystem
access, no process spawning, no global state. Every input is an already-parsed
machine-layer value or plain document text, and every output is a protocol
diagnostic or a Markdown string.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and
owned by the toolchain. Leave it alone. Create this module as its own member
crate in a subdirectory named `lsp_ml/`: `lsp_ml/Cargo.toml` (package name
`lsp_ml`) and `lsp_ml/src/lib.rs`. Touch nothing outside `lsp_ml/`. Ensure
`cargo test` passes from the workspace root before finishing.

The protocol types come from the `tower-lsp-server` crate (version `0.23`, with
its `proposed` feature enabled), which you may add as a crates.io dependency: its
`ls_types` module provides the `Diagnostic` and `DiagnosticSeverity` types this
module produces. Add no other external dependency beyond the declared sibling
crates.

## Builds on other modules of this workspace

Use each declared sibling crate's public API; do not reimplement its types or
logic. Read each one's real public API from its own source rather than assuming a
signature here. The position-to-protocol conversions and text helpers this module
composes on, and the machine-layer value and its per-entry records the signatures
below name, are all provided by declared siblings; take each from its owning
crate. A machine layer holds an ordered list of entries; each entry carries the
kind of remark it is, a one-line message, an optional multi-line reasoning string,
an optional suggestion string, and the one-based prompt line range (a start and an
end) the remark covers. Read these through the types' public accessors.

## The severity mapping

Expose `ml_severity(kind: MlKind) -> DiagnosticSeverity`, where `MlKind` is the
machine-layer entry kind from the declared schema sibling. It maps each kind to
the severity the editor shows:

- an ambiguity is an error,
- an assumption or a no-op is a warning,
- a note is information.

## The diagnostics

Expose `ml_diagnostics(ml: &Ml, body_start_line: usize, doc_lines: &[&str]) -> Vec<Diagnostic>`,
where `Ml` is the machine-layer value from the schema sibling and `doc_lines` are
the document's lines. Produce one diagnostic per entry, in entry order:

- The entry's prompt line range is one-based and relative to the prompt body.
  Convert each end of it to a zero-based document line by adding
  `body_start_line`, then subtracting one: the start document line is
  `body_start_line + start - 1` and the end document line is
  `body_start_line + end - 1`, where `start` and `end` are the entry's prompt
  line range treated as `usize`.
- The end character is the UTF-16 length (via the conversion sibling's length
  helper) of the document line at the end document line, or `200` when that index
  is past the end of `doc_lines`.
- The diagnostic's range spans from the start document line at character zero to
  the end document line at that end character (built through the conversion
  sibling's range helper). Its severity is `ml_severity` of the entry's kind, its
  message is a clone of the entry's message, and its source is exactly the string
  `napl-mapl`. Every other diagnostic field takes its default.

## The hover section

Expose `ml_hover_markdown(entries: &[&MlEntry]) -> String`, where `MlEntry` is the
per-entry record from the schema sibling. Build a list of lines, then join them
with a single newline (`\n`) between each. The list begins with exactly two lines,
the bold header and then an empty line:

    **machine says**

Then, for each entry in order, append:

- One line: a dash, a space, the kind label wrapped in underscores, a space, an
  em-dash, a space, then the entry's message. Write the em-dash as the single
  character `\u{2014}`. The kind label is `ambiguity` for an ambiguity,
  `assumption` for an assumption, `note` for a note, and `no-op` for a no-op. For
  an entry whose message is `odd literal` and kind ambiguity this line reads
  exactly `- _ambiguity_ \u{2014} odd literal`.
- Then, only when the entry's reasoning is not empty after trimming surrounding
  whitespace, one further line: two spaces followed by the reasoning string
  verbatim.
- Then, only when the entry has a suggestion that is not empty after trimming, a
  fenced block of exactly three lines: a line that is three backticks, a line that
  is the suggestion string verbatim, and a line that is three backticks.

With no entries the result is the header and the trailing empty line joined, so a
value ending in a single newline: `**machine says**\n`.

## Public surface and comments

`ml_severity`, `ml_diagnostics`, and `ml_hover_markdown` are the public surface.
Documentation appears only as a `///` doc-comment on a public item; where the
workspace convention earns a note, that is the only form it takes. The generated
Rust carries no crate-level or module-level `//!` doc-comment anywhere, and zero
ordinary code comments: no `//` line comments and no `/* */` block comments
anywhere, in runtime code or tests, including no `//!` header on the file. The code
must be self-explanatory; every other explanation of how or why the code works is
omitted rather than written as a comment.
