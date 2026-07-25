# Markdown builders for the language-server hover layer

This module is the **pure** set of Markdown builders the hover read path uses:
the reverse-hover blocks shown on a generated line, the module hover shown on a
prompt token, and the attribution snippet shown on a prompt body line. It is
pure: no filesystem access, no process spawning, no global state. Every input is
already-loaded data (already-read prompt text, an already-parsed map, an
already-read generated source), so this module reads nothing itself; the read
path that owns filesystem access loads each value and passes it in.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and
owned by the toolchain. Leave it alone. Create this module as its own member
crate in a subdirectory named `lsp_hover_render/`:
`lsp_hover_render/Cargo.toml` (package name `lsp_hover_render`) and
`lsp_hover_render/src/lib.rs`. Touch nothing outside `lsp_hover_render/`. Ensure
`cargo test` passes from the workspace root before finishing.

The protocol types come from the `tower-lsp-server` crate (version `0.23`, with
its `proposed` feature enabled), which you may add as a crates.io dependency: its
`ls_types` module provides the `HoverContents`, `MarkupContent`, and `MarkupKind`
types this module produces. Add no other external dependency beyond the declared
sibling crates.

## Builds on other modules of this workspace

Use each declared sibling crate's public API; do not reimplement its types or
logic. Read each one's real public API from its own source rather than assuming a
signature here. The text-splitting helper, the Markdown fence language for a
file, the prompt-body line model with the absolute document line at which the
body begins, the reverse crate's match record and its prompt-line absolute-range
helper, the map type with its module-presence and declared-targets helpers, the
IR type with its function list, the generated module-file record, and the
attribution entry with its file, one-based line range, and note are all provided
by declared siblings; take each from its owning crate. An attribution entry
carries a file path, a one-based line range with a start line and an end line,
and a note. A generated module-file record carries a target name and a file
path. A reverse match record carries a prompt file path, a note, and a prompt
line range. An IR value carries a function list, and each function carries a
signature string.

## The line budget

The module-hover code preview and its truncation share one budget: the first
forty lines of a generated file are shown, and a file longer than forty lines is
truncated. Bind this budget as a single private constant with the value forty and
use it in both places.

## Wrapping a string as hover contents

Expose `markdown_contents(value: String) -> HoverContents`: the given string
wrapped as Markdown markup contents, that is markup contents whose kind is the
Markdown markup kind and whose value is the given string.

## The reverse-hover blocks

Expose `reverse_hover_block(m: &ReverseMatch, text: &str) -> Vec<String>`, where
`ReverseMatch` is the reverse crate's match record and `text` is the full text of
the prompt file the match points into. The read path reads each prompt file in
turn and appends these blocks, preserving the per-match read-then-render order.

Build the prompt body model from `text` and resolve the match's prompt line range
against the body's start line through the reverse crate's absolute-range helper
into a zero-based start document line and end document line. Split `text` into
document lines. The quoted span is the inclusive slice of those document lines
from the start document line through the end document line, where the end index is
first clamped to the last valid line index (the line count less one, saturating
at zero); when that inclusive range does not address a valid slice, the span is
empty. Join the span's lines with a single newline.

Return exactly three strings in this order:

- The heading. Concatenated with no extra separators, it begins with two
  asterisks, then the single character `\u{21E0}` (a leftwards dashed arrow), then
  one space, then the match's base name, then a colon, then the one-based start
  document line (the start document line plus one), then two asterisks, then one
  space, then the single character `\u{2014}` (an em dash), then one space, then
  the note. The base name is the final segment of the match's prompt file, that is
  the text after the last forward slash, or the whole prompt file when it has no
  slash. The note is the match's note, or exactly the word `prompt` when the
  match's note is empty.
- The quote. Split the joined span on newline, prefix each resulting piece with a
  greater-than sign followed by one space, and rejoin the prefixed pieces with a
  single newline. An empty span splits into a single empty piece, so it yields one
  line that is a greater-than sign followed by one space.
- An empty string.

## The module hover

Expose `module_markdown(module: &str, map: &NaplMap, ir: Option<&Ir>, implementation: Option<&ModuleFile>, code: Option<&str>) -> String`,
where `NaplMap` is the map type, `Ir` is the IR type, and `ModuleFile` is the
generated module-file record. `implementation` is the chosen generated file, and
`code` is its already-read source, or `None` when that file is missing.

When the map does not have the module (via the map crate's presence helper),
return exactly `**module ` then a backtick, the module name, a backtick, then
`** \u{2014} not generated yet \u{2014} run ` then a backtick, `napl gen`, a
backtick, then a period; that is the whole string
```
**module `MODULE`** — not generated yet — run `napl gen`.
```
with `MODULE` the module name and each `—` the character `\u{2014}`.

Otherwise assemble a list of lines and join them with a single newline at the end.
Begin with these two lines:

- `### module ` then a backtick, the module name, a backtick.
- `**targets:** ` then the declared targets. The declared targets come from the
  map crate's declared-targets helper for this module, joined with a comma and a
  space; when there are none the targets text is exactly `(none)`.

Then, only when an IR value is present and its function list is non-empty, append
an empty-string line, then the line `**signatures (IR)**`, then one line per
function that is a hyphen, a space, a backtick, the function's signature, and a
backtick, in function order.

Then branch on the generated file:

- When there is no implementation file, append an empty-string line and the line
  `_no generated code yet ` then the character `\u{2014}`, ` run ` a backtick,
  `napl gen`, a backtick, `._`, and return the joined lines.
- Otherwise when there is no code, append an empty-string line and the line
  `_generated file missing: ` a backtick, the implementation file's path, a
  backtick, ` ` the character `\u{2014}`, ` run ` a backtick, `napl gen`, a
  backtick, `._`, and return the joined lines.
- Otherwise, split the code into lines. The snippet is the first lines of the
  code up to the line budget, joined with a single newline. The truncation marker
  is, only when the code has more lines than the budget, a single newline followed
  by the character `\u{2026}` (a horizontal ellipsis), and otherwise the empty
  string. Append an empty-string line, then the line `**generated (` the
  implementation's target, `) ` the character `\u{2014}`, ` ` a backtick, the
  implementation file's path, a backtick, `**`. Then append a line that is three
  backticks immediately followed by the Markdown fence language for the
  implementation file's path (via the fence sibling). Then append a line that is
  the snippet immediately followed by the truncation marker. Then append a line
  that is three backticks. Return the joined lines.

## The attribution hover

Expose `attribution_markdown(entries: &[&AttributionEntry], codes: &[Option<String>]) -> Option<String>`,
where `AttributionEntry` is the attribution entry type. Each entry is paired in
lockstep with the code at the same position, which is that entry's already-read
generated source or `None`. Assemble a list of lines by walking the entries paired
with the codes in order. For each pair:

- The heading is the entry's note, or exactly `implemented by` when the entry's
  note is empty. Append a line that is two asterisks, the heading, two asterisks,
  one space, the character `\u{2014}`, one space, a backtick, the entry's file, a
  backtick, ` lines `, the entry's start line, the character `\u{2013}` (an en
  dash), and the entry's end line.
- When there is code for this entry, split it into lines. The start index is the
  entry's start line as a zero-based index (its one-based start line less one).
  The end index is the entry's end line, but no larger than the number of code
  lines. Only when the start index is strictly less than the end index, append a
  line that is three backticks immediately followed by the Markdown fence language
  for the entry's file, then a line that is the code lines from the start index up
  to the end index joined with a single newline, then a line that is three
  backticks.

When no lines were assembled at all, return `None`; otherwise return the lines
joined with a single newline, wrapped as present.

## Public surface and comments

`markdown_contents`, `reverse_hover_block`, `module_markdown`, and
`attribution_markdown` are the public surface. Any non-ASCII character the
generated Rust needs, in runtime code or tests, is written as a Rust `\u{...}`
escape rather than as a literal character. Documentation appears only as a `///`
doc-comment on a public item; where the workspace convention earns a note, that is
the only form it takes. The generated Rust carries no crate-level or module-level
`//!` doc-comment anywhere, and zero ordinary code comments: no `//` line comments
and no `/* */` block comments anywhere, in runtime code or tests, including no
`//!` header on the file. The code must be self-explanatory; every other
explanation of how or why the code works is omitted rather than written as a
comment.
