# Pure resolution helpers for the language server

This module is the **pure** set of resolution helpers the hover, navigation, and
diagnostics layers share: workspace-relative paths, prompt-body context at a
document position, the prompt-file location a reverse match points to, file
ordering, the machine (blame) label for a generated line, and the Markdown fence
language for a file. It is pure: no filesystem access, no process spawning, no
global state. Every input is already-read text or an already-resolved value, and
the read paths that own filesystem access assemble these results.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and
owned by the toolchain. Leave it alone. Create this module as its own member
crate in a subdirectory named `lsp_context/`: `lsp_context/Cargo.toml` (package
name `lsp_context`) and `lsp_context/src/lib.rs`. Touch nothing outside
`lsp_context/`. Ensure `cargo test` passes from the workspace root before
finishing.

The protocol types come from the `tower-lsp-server` crate (version `0.23`, with
its `proposed` feature enabled), which you may add as a crates.io dependency: its
`ls_types` module provides the `Location` type this module produces. Add no other
external dependency beyond the declared sibling crates.

## Builds on other modules of this workspace

Use each declared sibling crate's public API; do not reimplement its types or
logic. Read each one's real public API from its own source rather than assuming a
signature here. The position-to-protocol conversions and text helpers, the
frontmatter parse, the prompt-body line model and its doc-line-to-body-line
lookup, the reverse-match record and its prompt-line resolver, the blame line
record and first-prompt-diff-line helper, the map type, and the reverse
attribution-source and generated-path records the signatures below name are all
provided by declared siblings; take each from its owning crate.

## The shared value types

Expose these three public structs whose fields are all public and carry sibling
types by their real names:

- `GeneratedContext` describes a generated file resolved against its workspace and
  holds: `rel_full: String` (the file's workspace-relative path), `info` (the
  reverse crate's generated-path info), `map` (the map type from the map sibling),
  and `sources` (a `Vec` of the reverse crate's attribution-source records).
- `BodyContext` describes the prompt line at a document position and holds:
  `module: String` and `body_line: u32`.
- `Mechanical` holds the blame result and prompt-diff-by-gen table for a generated
  file: `blamed` (a `Vec` of the blame crate's blame-line records) and
  `prompt_diff_by_gen` (a `std::collections::HashMap` from `i64` gen number to the
  `String` prompt diff for that gen).

## The relative path

Expose `rel_to(root: &Path, path: &Path) -> String`: the path of `path` relative
to `root`, in POSIX form. Strip the `root` prefix from `path`, falling back to
`path` unchanged when it is not under `root`, then render it lossily to a string
and replace the platform's main path separator with a forward slash so the result
always uses `/`.

## The body context

Expose `resolve_body_context(text: &str, line: u32) -> Option<BodyContext>`: the
prompt module and body-relative line at the zero-based document line `line`, or
`None` when the frontmatter is invalid or the position is outside the body. Parse
the frontmatter of `text` and take the module from the successful parse (any parse
failure yields `None`). Build the prompt body model from `text` and look up the
body line for the document line (widening `line` to the lookup's signed type);
when that lookup yields nothing, return `None`. Otherwise return a `BodyContext`
whose `module` is the parsed module and whose `body_line` is that body line as a
`u32`.

## The prompt-file location

Expose `prompt_location_from_text(abs: &Path, text: &str, m: &ReverseMatch) -> Option<Location>`,
where `ReverseMatch` is the reverse crate's match record. `abs` is used only to
build the URI. Build the prompt body model from `text`, resolve the match's prompt
line range against it through the reverse crate's prompt-line resolver into a
zero-based start document line and end document line, and split `text` into lines.
The end character is the UTF-16 length (via the conversion sibling's length
helper) of the line at the end document line, or `0` when that index is past the
end. Return a `Location` whose URI is built from `abs` through the conversion
sibling's path-to-URI helper (returning `None` when the path cannot be encoded)
and whose range (built through the conversion sibling's range helper) runs from
the start document line at character zero to the end document line at that end
character.

## The mechanical label

Expose `mechanical_label(mechanical: &Mechanical, line1: usize) -> Option<String>`:
the "caused by gen" label for the one-based generated line `line1`, or `None` when
that line has no blame. Find the blame entry whose line equals `line1`; when none
matches, return `None`. Look up the prompt diff for that entry's gen number in the
table, treating a missing entry as an empty diff, and take its first prompt-diff
line through the blame sibling's helper. The date is the first ten bytes of the
entry's timestamp when byte offset ten falls on a valid character boundary, and
otherwise the entire timestamp unchanged: take a checked byte-prefix of length ten
and fall back to the whole timestamp when that prefix is not a valid boundary, so
this never panics, whatever bytes the timestamp holds. When the first prompt-diff
line is empty the edit description is
exactly `initial generation`; otherwise it is `prompt edit: ` followed by that
first line. Return exactly `caused by gen #{gen} MIDDLEDOT {date} MIDDLEDOT {edit}`,
where `{gen}` is the entry's gen number, and each `MIDDLEDOT` is a space, the
single middle-dot character `\u{00B7}`, and a space. For gen 3, date
`2026-07-25`, and no prompt edit, the label reads exactly
`caused by gen #3 \u{00B7} 2026-07-25 \u{00B7} initial generation`.

## The fence language

Expose `fence_lang(file_path: &str) -> &'static str`: the Markdown fence language
for a file's extension, matched case-insensitively. The extension `ts` or `tsx`
gives `ts`; `js` or `jsx` gives `js`; `css` gives `css`; `html` gives `html`;
anything else, including a file with no extension, gives `text`.

## The file ordering

Expose `ordered_files<T, F: Fn(&T) -> &str>(files: Vec<T>, path_of: F) -> Vec<T>`:
reorder `files` so implementation files come before test files, preserving the
original relative order within each group (a stable partition). A path is a test
file exactly when, lowercased, it contains `.test.` and the portion after the last
occurrence of `.test.` is non-empty and consists only of ASCII alphabetic
characters; every other path, including one whose post-`.test.` portion is empty
or contains a digit, is an implementation file.

## Public surface and comments

The three structs, `rel_to`, `resolve_body_context`, `prompt_location_from_text`,
`mechanical_label`, `fence_lang`, and `ordered_files` are the public surface.
Documentation appears only as a `///` doc-comment on a public item; where the
workspace convention earns a note, that is the only form it takes. The generated
Rust carries no crate-level or module-level `//!` doc-comment anywhere, and zero
ordinary code comments: no `//` line comments and no `/* */` block comments
anywhere, in runtime code or tests, including no `//!` header on the file. The code
must be self-explanatory; every other explanation of how or why the code works is
omitted rather than written as a comment.
