# Frontmatter and status diagnostics for the language server

This module is the **pure** builder of the editor diagnostics that come from a
prompt's frontmatter validity and its already-computed status (clean, stale,
drifted, unattributed). The machine-layer squiggles are built elsewhere; this
module covers the frontmatter check, the DRIFT / prompt-stale status diagnostic,
and the small helpers around them. It is pure: no filesystem access, no process
spawning, no global state. Every input is document text or an already-computed
status value.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and
owned by the toolchain. Leave it alone. Create this module as its own member
crate in a subdirectory named `lsp_diagnostics_render/`:
`lsp_diagnostics_render/Cargo.toml` (package name `lsp_diagnostics_render`) and
`lsp_diagnostics_render/src/lib.rs`. Touch nothing outside
`lsp_diagnostics_render/`. Ensure `cargo test` passes from the workspace root
before finishing.

The protocol types come from the `tower-lsp-server` crate (version `0.23`, with
its `proposed` feature enabled), which you may add as a crates.io dependency: its
`ls_types` module provides the `Diagnostic` and `DiagnosticSeverity` types. The
YAML validity check uses `serde_yaml` (version `0.9`), which you may also add as a
crates.io dependency. Add no other external dependency beyond the declared sibling
crates.

## Builds on other modules of this workspace

Use each declared sibling crate's public API; do not reimplement its types or
logic. Read each one's real public API from its own source rather than assuming a
signature here. The position-to-protocol conversions and the line-splitting helper,
the document scanner and its frontmatter region result, the frontmatter parse, and
the prompt status value the signatures below name are all provided by declared
siblings; take each from its owning crate. The scanner's frontmatter result
reports whether a frontmatter region is present and, when present, an optional span
whose start and end each carry a zero-based line.

## The frontmatter diagnostics

Expose `frontmatter_diagnostics(text: &str) -> Option<Vec<Diagnostic>>`: the
frontmatter diagnostics to publish and stop on, or `None` when the frontmatter is
present and valid so classification may proceed.

Scan the document. When the scan reports a frontmatter region is present:

- If the scan also gives a frontmatter span, split `text` into lines and take the
  inner block: its inner start line is the span's start line, and its inner end
  line is the smaller of the span's end line and the last line index of the
  document (the line count less one, saturating at zero). Join the document lines
  from the inner start through the inner end inclusive with a single newline
  between them, treating an out-of-range slice as empty. Parse that joined inner
  block as a single YAML value. On a parse error, determine a zero-based line and
  character: when the error carries a location, the line is the inner start plus
  the location's one-based line less one (saturating), and the character is the
  location's one-based column less one (saturating); when the error carries no
  location, the line is the inner start and the character is zero. Return a single
  diagnostic built by `error_diagnostic` from that line, that character, that
  character plus one, and the message `YAML frontmatter error: ` followed by the
  error's own display.
- When the frontmatter is present and either has no span or parses cleanly, return
  `None`.

When the scan reports no frontmatter region is present, return a single diagnostic
built by `error_diagnostic` at line zero, characters zero to one, whose message is
exactly:

    missing YAML frontmatter: a prompt file must start with a --- delimited block

## The status diagnostic

Expose `status_diagnostic(status: PromptStatus, module: &str) -> Option<Diagnostic>`,
where `PromptStatus` is the status value from the classify sibling and `module` is
the prompt's module name used in the DRIFT remediation text.

- For a drift status carrying a target and a file, produce an error diagnostic
  whose range covers line zero characters zero to three, whose source is exactly
  `napl`, and whose message is exactly, as one line, `DRIFT: generated file `, the
  file, ` was edited `, an em-dash written as the single character `\u{2014}`,
  ` it no longer matches the prompt. Resolve: (1) napl reconcile `, the module,
  ` to fold the edit into your prompt (coming soon); (2) napl gen `, the target,
  ` --module `, the module, ` --force to discard the edit; (3) edit the prompt to
  describe the change, then napl gen `, the target, and a final period. Every other
  diagnostic field takes its default.
- For a prompt-stale status carrying a detail, produce an information-severity
  diagnostic whose range covers line zero characters zero to three, whose source is
  exactly `napl`, and whose message is `prompt changed since last gen (`, the
  detail, `)`, a space, an em-dash written as `\u{2014}`, then ` run napl gen`.
- For a clean or an unattributed status, return `None`.

## The single-line error diagnostic

Expose `error_diagnostic(line: usize, start_char: usize, end_char: usize, message: String) -> Diagnostic`:
an error-severity diagnostic whose range (through the conversion sibling's range
helper) covers the single `line` from `start_char` to `end_char`, whose source is
exactly `napl`, and whose message is the given message. Every other diagnostic
field takes its default.

## The module name

Expose `module_of(text: &str) -> String`: the prompt's module name from parsing
`text`'s frontmatter, or the empty string when the frontmatter is invalid.

## Public surface and comments

`frontmatter_diagnostics`, `status_diagnostic`, `error_diagnostic`, and `module_of`
are the public surface. Documentation appears only as a `///` doc-comment on a
public item; where the workspace convention earns a note, that is the only form it
takes. The generated Rust carries no crate-level or module-level `//!` doc-comment
anywhere, and zero ordinary code comments: no `//` line comments and no `/* */`
block comments anywhere, in runtime code or tests, including no `//!` header on the
file. The code must be self-explanatory; every other explanation of how or why the
code works is omitted rather than written as a comment.
