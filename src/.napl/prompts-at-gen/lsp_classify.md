# Read-only prompt status classification for the language server

This module is the **pure** classifier the server uses to turn a prompt's state
into a diagnostic: is the prompt clean, stale, drifted, or unattributed. It mirrors
the CLI's status classifier but returns a value instead of printing, so the server
can render squiggles without depending on the CLI. It is pure: no filesystem access,
no hashing of files on disk, no process spawning. The one expensive check, whether a
generated file has drifted from its recorded hash, is performed by the server's read
path and passed in as a precomputed value, so this module never reads a generated
file itself.

Classification is staged in two calls so the read path only samples drift when it
can matter. Stage one (`prepare`) parses and validates the prompt's frontmatter and
reports whether the map already holds a record for this prompt; the read path then
samples drift only when a record exists. Stage two (`finish`) combines the stage-one
state with the sampled drift result to produce the final status.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned
by the toolchain. Leave it alone. Create this module as its own member crate in a
subdirectory named `lsp_classify/`: `lsp_classify/Cargo.toml` (package name
`lsp_classify`) and `lsp_classify/src/lib.rs`. Touch nothing outside `lsp_classify/`.
Ensure `cargo test` passes from the workspace root before finishing. Add no external
crates.io dependency; use only the declared sibling crates.

## Builds on other modules of this workspace

Use each declared sibling crate's public API; do not reimplement its types or logic.
Read each one's real public API from its own source rather than assuming a signature
here. The content hash of the raw prompt, the frontmatter parse that yields the
declared `targets` list (or fails with its own frontmatter error, surfaced through
the contract below), and the map and record types the signatures below name are all
provided by declared siblings; take each from its owning crate. The map holds prompt
records keyed by the prompt's project-relative path; each prompt record holds
per-target records keyed by target name; each per-target record carries an optional
recorded prompt hash from its last generation and an optional unattributed flag.
Look these up and iterate them through the types' public accessors.

## The frontmatter error contract

The frontmatter parser's own error `Display` rewords the messages the server's
observable contract depends on, so this module does not surface that `Display`.
Instead, when parsing fails, convert the frontmatter error into exactly these message
strings (this is the pinned observable contract) and return the string as the `Err`:

- The missing-frontmatter case becomes exactly:

        missing YAML frontmatter: a prompt file must start with a --- delimited block

- The invalid-YAML case becomes `invalid YAML frontmatter: {inner}` where `{inner}`
  is the inner YAML error's `Display`.
- The empty-module case becomes exactly:

        module must not be empty

- The invalid-test-field case becomes `{field} must be a mapping` where `{field}` is
  the offending field's name.

## The status value

Expose a public enum `PromptStatus` with exactly these variants:

- `Clean` carries nothing: the prompt is locked, attributed, and matches its last
  generation.
- `PromptStale` carries a single named field `detail: String`: the prompt was never
  generated, or a declared target was not generated, or the prompt changed since its
  last generation.
- `Drift` carries two named fields `target: String` and `file: String`: a generated
  file was edited or deleted out from under its recorded hash.
- `Unattributed` carries nothing: generated files exist but attribution failed.

## Stage one: `Prepared` and `prepare`

Expose a public struct `Prepared` that holds the stage-one state privately: the
prompt's content hash, its declared targets, and whether the map already holds a
record for this prompt. It exposes one public method:

- `needs_drift(&self) -> bool`: whether the read path must sample drift for this
  prompt, which is true exactly when the map already holds a record for it.

Expose `prepare(rel_path: &str, raw: &str, map: &NaplMap) -> Result<Prepared, String>`
where `NaplMap` is the map type from the `schemas_map` crate. It:

1. Parses the frontmatter of `raw`. On failure, returns the frontmatter-error message
   from the contract above as the `Err`.
2. Computes the prompt's content hash over the full `raw` string.
3. Takes the declared targets from the parsed frontmatter.
4. Records whether the map holds a record for `rel_path`.

and returns the `Prepared` carrying those three pieces of state.

## Stage two: `finish`

Expose `finish(prepared: &Prepared, rel_path: &str, map: &NaplMap, drift: Option<(String, String)>) -> PromptStatus`,
where `drift` is the `(target, file)` pair the read path sampled, or `None` when
there was no drift or no record. It classifies in exactly this order:

1. Look up the map's record for `rel_path`. When a record is present:
   - If `drift` is `Some((target, file))`, return `Drift { target, file }` at once
     (drift wins over unattributed).
   - Otherwise, if any of the record's per-target records has its unattributed flag
     set to true, return `Unattributed`.
2. When there is no record for `rel_path`, return `PromptStale` with the detail
   exactly `never generated`.
3. Otherwise, walk the prompt's declared targets in order against the present record:
   - If the record has no per-target record for a declared target, return
     `PromptStale` with the detail exactly `{target}: not generated`, where
     `{target}` is that declared target, and stop.
   - Otherwise, if that per-target record's recorded prompt hash is absent or differs
     from the prompt's content hash, return `PromptStale` with the detail exactly
     `prompt changed since gen`, and stop.
4. When every declared target has a per-target record whose recorded prompt hash
   equals the prompt's content hash, return `Clean`.

## Public surface and comments

`PromptStatus`, `Prepared`, `Prepared::needs_drift`, `prepare`, and `finish` are the
public surface. Documentation appears only as a `///` doc-comment on a public item;
where the workspace convention earns a note, that is the only form it takes. The
generated Rust carries no crate-level or module-level `//!` doc-comment anywhere, and
zero ordinary code comments: no `//` line comments and no `/* */` block comments
anywhere, in runtime code or tests, including no `//!` header on the file. The code
must be self-explanatory; every other explanation of how or why the code works is
omitted rather than written as a comment.
