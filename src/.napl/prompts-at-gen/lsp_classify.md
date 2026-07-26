# Read-only prompt status classification for the language server, across the map-to-store transition

This module is the **pure** classifier the language server uses to turn a prompt's state
into a diagnostic value: is the prompt clean, stale, drifted, or unattributed. During the
map-to-store transition it carries BOTH classifiers side by side, sharing one observable
`PromptStatus` shape:

- The JOURNAL-ERA two-stage classifier (`prepare`/`Prepared`/`finish`), preserved exactly
  from the committed module, compares the map's recorded prompt hash and a sampled drift
  result against recorded map hashes. The currently generated `lsp_state_io` calls it until
  that shell takes its own store switch gen; it is neither a stub nor a delegation to the
  store path.
- The STORE-ERA mapping (`status_for`, fed by the `prepare_at_head`/`PreparedAtHead`
  preparation) maps the store reducer's own `store_reduce::Classification` verdict onto the
  same `PromptStatus`. `prepare_at_head` and `PreparedAtHead` are transitional names (a
  dual-window artifact ruled by HALT-A1b), taking the canonical `prepare`/`Prepared` only at
  the retirement slice after the consumer switches; `status_for` keeps its canonical name now.

Both classifiers are pure: no filesystem access, no hashing of files on disk, no store read,
no process spawning. For the store era the reducer's HEAD walk and the working-tree sampling
live in the read-only I/O shell (`lsp_state_io`), which computes the observed working state,
reads the reducer's verdict, samples the head tree to name a drifted file, and hands this
module the verdict, the module-presence signal, the target, and the drifted file through
`status_for`; the store era of this module owns only the `PromptStatus` shape and the total,
pinned mapping of every classification into it.

The store-era mapping adopts exactly one cross-surface classification policy: the same folds
the CLI status classifier (`statusclass_io`) already pins on the reducer's `Classification`.
The LSP and the CLI therefore read one identical verdict-to-status policy, so a prompt
classifies the same whether the editor squiggles it or `napl status` prints it, and no second
policy can drift from the first.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned by
the toolchain. Leave it alone. Create this module as its own member crate in a
subdirectory named `lsp_classify/`: `lsp_classify/Cargo.toml` (package name
`lsp_classify`) and `lsp_classify/src/lib.rs`. Touch nothing outside `lsp_classify/`.
Ensure `cargo test` passes from the workspace root before finishing. Add no external
crates.io dependency; use only the declared sibling crates.

## Builds on other modules of this workspace

Use each declared sibling crate's public API; do not reimplement its types or logic.
Read each one's real public API from its own source rather than assuming a signature
here.

- **`store_reduce`** (`../store_reduce`) supplies the classification verdict this module
  maps. It uses the `store_reduce::Classification` enum with its variants `Clean`,
  `NeverGenerated`, `PromptStale`, `Drifted`, `Unattributed`, `Reworded`, `Interrupted`,
  `Moved`, and `CurrentStateOnly`. This module never recomputes a classification; it
  receives the reducer's verdict from the read path and folds it.
- **`schemas_frontmatter`** (`../schemas_frontmatter`) supplies the frontmatter parse
  that yields the prompt's declared `module` and `targets`, and the frontmatter error
  type whose cases the contract below rewords. Take the parse and the error variants
  from this crate's public API.
- **`schemas_map`** (`../schemas_map`) supplies the `NaplMap` type both eras accept. The
  journal-era `prepare`/`finish` read it as the drift, attribution, and recorded-prompt-hash
  authority (its prompt records keyed by the prompt's project-relative path, each holding
  per-target records keyed by target name, each carrying an optional recorded prompt hash and
  an optional unattributed flag). The store-era `prepare_at_head` no longer reads the map as a
  drift or attribution authority, and never consults it for a recorded prompt hash, but the
  store read path still threads it through for signature stability.
- **`hash`** (`../hash`) backs the journal-era classifier only: it supplies the content hash
  of the raw prompt that `prepare` records and `finish` compares against each per-target
  record's recorded prompt hash. The store-era mapping never hashes on disk.

## The frontmatter error contract

The frontmatter parser's own error `Display` rewords the messages the server's
observable contract depends on, so this module does not surface that `Display`. Instead,
when parsing fails, convert the frontmatter error into exactly these message strings
(this is the pinned observable contract, unchanged from the pre-store classifier) and
return the string as the `Err`:

- The missing-frontmatter case becomes exactly:

        missing YAML frontmatter: a prompt file must start with a --- delimited block

- The invalid-YAML case becomes `invalid YAML frontmatter: {inner}` where `{inner}` is
  the inner YAML error's `Display`.
- The empty-module case becomes exactly:

        module must not be empty

- The invalid-test-field case becomes `{field} must be a mapping` where `{field}` is the
  offending field's name.

## The status value

Expose a public enum `PromptStatus` with exactly these variants, unchanged in shape from
the pre-store classifier so every downstream renderer keeps consuming it byte for byte:

- `Clean` carries nothing: the prompt is clean at HEAD, raising no diagnostic.
- `PromptStale` carries a single named field `detail: String`: the prompt was never
  generated, or a declared target was not generated, or the prompt changed since its last
  generation.
- `Drift` carries two named fields `target: String` and `file: String`: a generated file
  drifted from its head-recorded blob. The `file` is the drifted path the read path
  sampled from the head tree.
- `Unattributed` carries nothing: generated files exist and match but were never
  attributed.

These variants and their fields are the observable contract `lsp_diagnostics_render`
consumes: its `status_diagnostic` renders a `Drift { target, file }` into the pinned
`DRIFT: generated file {file} was edited ...` squiggle (naming the file and, in its
remediation, the target and module) and a `PromptStale { detail }` into the pinned
`prompt changed since last gen ({detail}) ...` squiggle, so the `detail` strings and the
`file` this module carries are rendered verbatim and must be byte-exact.

## The store-era preparation entry point (`prepare_at_head`)

Expose a public struct `PreparedAtHead` that holds the stage-one state privately: the
prompt's declared `module` name and its declared `targets` list. `PreparedAtHead` is the
transitional name (a dual-window artifact ruled by HALT-A1b); it takes the canonical name
`Prepared` only at the retirement slice, after the consumer has switched. It exposes two
public methods:

- `module(&self) -> &str`: the prompt's declared module name.
- `targets(&self) -> &[String]`: the prompt's declared targets, in declaration order.

Expose `prepare_at_head(rel_path: &str, raw: &str, map: &NaplMap) -> Result<PreparedAtHead,
String>` where `NaplMap` is the map type from the `schemas_map` crate. `prepare_at_head` is
the transitional name for the store-era preparation; it takes the canonical name `prepare`
only at retirement. It parses the frontmatter of `raw`; on failure it returns the
frontmatter-error message from the contract above as the `Err`. On success it takes the
declared module and declared targets from the parse and returns the `PreparedAtHead`
carrying them. It reads no recorded prompt hash and samples no drift: the store reducer owns
both, so the map argument is threaded only for the read path's signature and is not
consulted for a classification input. This is the store reseam of the journal-era stage-one
`prepare` (preserved below): it yields the module-and-target identity the read path resolves
the store verdict over.

## The classification mapping

Expose `status_for(classification: store_reduce::Classification, module_present: bool,
target: &str, drift_file: Option<&str>) -> PromptStatus`, the total, pinned mapping of one
reducer verdict for one target into the observable status. `module_present` is whether the
module has any state at HEAD (the read path computes it from
`store_reduce::prompt_bytes_at_head`), `target` is the target the verdict was computed
over, and `drift_file` is the head-tree path the read path sampled when the verdict is
`Drifted` (`None` otherwise). Map exactly, with no panic and no other output:

- `store_reduce::Classification::NeverGenerated`: when `module_present` is `false` the
  module has no state at HEAD, so return `PromptStale { detail }` with `detail` exactly
  `never generated`; when `module_present` is `true` the module is present but this
  `target` was not generated, so return `PromptStale { detail }` with `detail` exactly
  `{target}: not generated`, substituting the target name.
- `store_reduce::Classification::PromptStale`: return `PromptStale { detail }` with
  `detail` exactly `prompt changed since gen`.
- `store_reduce::Classification::Drifted`: return `Drift { target, file }`, where `target`
  is the target name and `file` is `drift_file` when it is `Some` (the drifted path the
  read path sampled from the head tree), or the empty string when it is `None`.
- `store_reduce::Classification::Unattributed`: return `Unattributed`.
- `store_reduce::Classification::Clean`: return `Clean`.
- `store_reduce::Classification::CurrentStateOnly`,
  `store_reduce::Classification::Moved`, `store_reduce::Classification::Reworded`, and
  `store_reduce::Classification::Interrupted`: return `Clean`. These four verdicts fold to
  the quiet answer exactly as the CLI status classifier folds them (a current-state-only,
  moved, reworded, or interrupted head is not a squiggle), so the LSP raises no diagnostic
  over them, the single cross-surface policy. The match over `store_reduce::Classification`
  is exhaustive: every variant maps, so a verdict never falls through and the classifier
  never panics.

The detail strings this module writes are the observable contract the LSP integration
suite pins through `lsp_diagnostics_render::status_diagnostic`: `never generated`,
`{target}: not generated`, and `prompt changed since gen` are each transcribed byte for
byte, identical to the pre-store classifier's `PromptStale` details, so the store mapping
reproduces every pre-store-expressible squiggle exactly.

## The journal-era two-stage classifier (`prepare`, `finish`), preserved

These two sections are preserved exactly from the committed module for the currently
generated `lsp_state_io`, which calls them until its store switch gen. The journal-era
`prepare`/`Prepared`/`finish` read the map and the content hash; they are neither stubs nor
delegations to `status_for`, and they carry the same `PromptStatus` the store era does.

### Stage one: `Prepared` and `prepare`

Expose a public struct `Prepared` that holds the stage-one state privately: the prompt's
content hash, its declared targets, and whether the map already holds a record for this
prompt. It exposes one public method:

- `needs_drift(&self) -> bool`: whether the read path must sample drift for this prompt,
  which is true exactly when the map already holds a record for it.

Expose `prepare(rel_path: &str, raw: &str, map: &NaplMap) -> Result<Prepared, String>`
where `NaplMap` is the map type from the `schemas_map` crate. It:

1. Parses the frontmatter of `raw`. On failure, returns the frontmatter-error message from
   the contract above as the `Err`.
2. Computes the prompt's content hash over the full `raw` string.
3. Takes the declared targets from the parsed frontmatter.
4. Records whether the map holds a record for `rel_path`.

and returns the `Prepared` carrying those three pieces of state.

### Stage two: `finish`

Expose `finish(prepared: &Prepared, rel_path: &str, map: &NaplMap, drift: Option<(String, String)>) -> PromptStatus`,
where `drift` is the `(target, file)` pair the read path sampled, or `None` when there was
no drift or no record. It classifies in exactly this order:

1. Look up the map's record for `rel_path`. When a record is present:
   - If `drift` is `Some((target, file))`, return `Drift { target, file }` at once (drift
     wins over unattributed).
   - Otherwise, if any of the record's per-target records has its unattributed flag set to
     true, return `Unattributed`.
2. When there is no record for `rel_path`, return `PromptStale` with the detail exactly
   `never generated`.
3. Otherwise, walk the prompt's declared targets in order against the present record:
   - If the record has no per-target record for a declared target, return `PromptStale`
     with the detail exactly `{target}: not generated`, where `{target}` is that declared
     target, and stop.
   - Otherwise, if that per-target record's recorded prompt hash is absent or differs from
     the prompt's content hash, return `PromptStale` with the detail exactly `prompt changed
     since gen`, and stop.
4. When every declared target has a per-target record whose recorded prompt hash equals the
   prompt's content hash, return `Clean`.

The journal-era `prepare`/`finish` had no committed frontmatter test cases (the committed
module declared `tests: []`), so none are added for them; they are preserved with their
committed behavior. This journal-era pair and its types are exactly the surface the
retirement marker's step 1 deletes once `lsp_state_io` has switched.

## Fixtures the corpus pins

The frontmatter corpus pins the pure `status_for` mapping directly: each case hands
`status_for` one `store_reduce::Classification` variant, a `module_present` boolean, the
target `rust`, and an optional drifted file, and asserts the returned `PromptStatus`
variant and its fields verbatim. The single drifted file used is `greeting/src/lib.rs`,
the head-tree path a drift sample names. No fixture reads a store or a filesystem: the
mapping is a pure fold and is pinned as one.

## Test and code discipline

The frontmatter test suite is a contract, not a sketch. Each case in it is realized by
its own dedicated test function that exercises only that case, so the number of dedicated
tests is at least the number of frontmatter cases. Never fold two or more cases into one
shared test, and a single test that loops over a table of inputs never counts as the
dedicated test any of those inputs requires: such a combined test may exist only as an
extra. Cases that differ only in their input while sharing a shape are still distinct
cases, each owed its own dedicated test.

Enumerate the case families, each owed its own dedicated verbatim test. The two
never-generated cases: the module-absent case asserting `PromptStale` with detail exactly
`never generated`, and the module-present target-absent case asserting `PromptStale` with
detail exactly `rust: not generated`, two distinct tests that never discharge one another
because one pins the whole-prompt detail and the other the per-target detail, and the sole
difference between them is the `module_present` boolean. The prompt-stale case asserting
`PromptStale` with detail exactly `prompt changed since gen`, distinct from both
never-generated cases. The drift case asserting `Drift` whose `target` is `rust` and whose
`file` is exactly `greeting/src/lib.rs`, never a `Drift` with an empty file. The
unattributed case asserting `Unattributed`. The clean case asserting `Clean`. The four
fold-to-clean cases, one each for `CurrentStateOnly`, `Moved`, `Reworded`, and
`Interrupted`, each its own dedicated test asserting `Clean`, none discharging another and
none discharging the genuine clean case: a case that pins `Clean` over `CurrentStateOnly`
never accepts a `PromptStale` or an error, and the current-state-only fold is never
collapsed into a never-generated status.

Beyond the mapping corpus, the crate carries dedicated tests for the store-era preparation
entry point and the frontmatter error contract, each named for what it pins: the missing
frontmatter message, the empty-module message, the invalid-YAML prefix, and the
invalid-test-field message are each asserted as their exact literals through `prepare_at_head`
over a crafted `raw`, and a successful `prepare_at_head` is asserted to expose the declared
module and targets. These are named supplemental tests and never counted as, nor substituted
for, any mapping case's dedicated test.

Inside a case's dedicated test, hand the code exactly the inputs that case names, and
assert its pinned expectation verbatim: the exact `PromptStatus` variant and the exact
field values, never a shorter or more convenient stand-in, never a re-derivation of a
value the case pins as a literal, and never a weakening of a pinned equality into an
`is_ok`, a membership, or a length-only check. The detail strings are asserted as their
full literals.

The named-substitution prohibitions for this module's confusable outputs are strict.
Never assert `Clean` where a case pins `PromptStale`, `Drift`, or `Unattributed`, nor the
reverse. Never write `never generated` where a case pins `rust: not generated` or the
reverse: the whole-prompt detail and the per-target detail are distinct and each is
transcribed as its case names it. Never write `prompt changed since gen` where a case pins
a never-generated detail. Never map `Drifted` to anything but `Drift`, and never drop its
`file` or `target`. Never map `CurrentStateOnly`, `Moved`, `Reworded`, or `Interrupted` to
anything but `Clean`.

Closing mandate on one-to-one case fidelity. Every case in the frontmatter suite is
realized by exactly one dedicated test that hands the code that case's own inputs and
asserts that case's own pinned `status` and fields, neither narrower nor recomputed. A
test that inspects a different or narrower property than its case declares, that swaps in a
neighboring input, or that weakens a pinned equality, does not discharge the case. The ten
mapping cases never discharge one another. Supplemental tests beyond the suite are named
for what they add and never counted as any suite case's dedicated test. The number of
dedicated tests is at least the number of frontmatter cases.

Write no explanatory line or block comments in the generated code, and no doc comment on
any private item. `PromptStatus`; the journal-era `Prepared`, `Prepared::needs_drift`,
`prepare`, and `finish`; and the store-era `PreparedAtHead`, `PreparedAtHead::module`,
`PreparedAtHead::targets`, `prepare_at_head`, and `status_for` are the public surface, each
carrying a `///` doc comment restating its contract; a public struct field or enum variant
carries a `///` doc comment only where its name alone does not convey the contract. The generated Rust carries no
crate-level or module-level `//!` doc-comment anywhere, and zero ordinary code comments: no
`//` line comments and no `/* */` block comments anywhere, in runtime code or tests,
including no `//!` header on the file. Use no em dashes anywhere in the generated code,
including inside string literals and doc comments. The code must be self-explanatory; every
other explanation of how or why the code works is omitted rather than written as a comment.

## RETIREMENT MARKER (post-C4, 3-gen alias dance)

This module is one arm of a same-identifier collision (HALT-A1b): the journal-era
`prepare`/`Prepared` and the store-era `prepare_at_head`/`PreparedAtHead` share the eventual
canonical names `prepare`/`Prepared`. `PromptStatus` is a shared type carried unchanged by
both eras and is never renamed or deleted, and `status_for` already holds its canonical name.
The retirement slice runs three gens so the whole-workspace gate stays green at every step:

1. This module: delete the journal-era `prepare(rel_path, raw, map)`, the journal-era
   `Prepared` struct and its `needs_drift` method, and `finish`; rename `prepare_at_head` to
   the canonical `prepare` and `PreparedAtHead` to the canonical `Prepared`; keep
   `prepare_at_head` as a thin forwarding function and `PreparedAtHead` as a type alias for
   the renamed `Prepared` so the not-yet-switched `lsp_state_io` still compiles. Drop the
   `hash` dependency, now that nothing uses it.
2. `lsp_state_io`: switch its call sites from `prepare_at_head`/`PreparedAtHead` back to
   `prepare`/`Prepared`.
3. This module: delete the `prepare_at_head` forwarding function and the `PreparedAtHead`
   type alias.

After step 3 the store-era preparation holds the canonical names `prepare`/`Prepared` with
the store signatures and no transitional name remains; `PromptStatus` and `status_for` are
untouched throughout. Regen-all must not run while the dual API or the transitional names are
present in this prompt.
