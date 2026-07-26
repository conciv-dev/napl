# Rendering `napl blame` output across the journal-to-store transition

## What this module is

This module renders `napl blame` output across the journal-to-store transition, and during the
transition it carries BOTH gen-summary surfaces side by side. The three committed pure renderers
(`mode_str`, `format_blame_row`, `why_line`) survive byte-identical and are carried unchanged. On
top of them the module holds two coexisting eras of the single-gen summary:

- the JOURNAL-ERA `render_blame_gen`, preserved exactly from the committed `blame_render`, which
  the currently generated `cmd_blame_io` still calls over an in-memory slice of
  `schemas_journal::JournalEntry` values until that shell takes its own store switch gen. It is
  neither a stub nor a delegation to the store path and it never reads the store; it keeps the
  pre-switch shell compiling and printing byte-identical output.
- the STORE-ERA `render_gen` (a single gen's summary from the event at an ordinal) and
  `render_prompt_diff` (one gen's prompt-diff string), which the store command shell
  (`cmd_blame_io`) injects as seams. Both take a `store_reduce::ObjectProvider` and read the
  reducer, so the store surface is no longer purely `blame`/`schemas_journal`; it composes on
  `store_reduce`, `store_objects`, `store_tree`, `gen_prompt_diff`, and `store_hash`. It never
  reimplements tree diffing, event materialization, prompt-diff derivation, or blob decoding.

Once `cmd_blame_io` switches to the store seams the journal-era `render_blame_gen` goes dead, and
the scheduled post-C4 retirement slice deletes it and its two dedicated cases (see the retirement
marker at the end of this prompt). The store-era renderers and the carried pure renderers are the
permanent surface.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned by the
toolchain, leave it alone. Create this module as its own member crate in a subdirectory named
`blame_render/`: `blame_render/Cargo.toml` (package name `blame_render`) and
`blame_render/src/lib.rs`. Touch nothing outside `blame_render/`. Ensure `cargo test` passes
from the workspace root before finishing. Add no external crates.io dependency other than
`serde_json`, used only to parse a legacy event's stored journal line; otherwise use only the
declared sibling crates.

## Builds on other modules

Use each declared sibling crate's public API; do not reimplement its types or logic. Read each
one's real public API from its own source rather than assuming a signature here.

- **`blame`**, **`schemas_journal`**: unchanged, for `BlameLine`, `first_prompt_diff_line`,
  the `JournalMode` labels (variants `Full`, `Incremental`, `Reconcile`, `Move`) the carried
  `mode_str` maps, and `schemas_journal::JournalEntry` (fields including `gen: i64`, `timestamp:
  String`, `module: String`, `target: String`, `prompt_diff: String`, `mode: JournalMode`, and
  `files: Vec<JournalFile>` where each `JournalFile` has a `path: String` field), which the
  carried journal-era `render_blame_gen` consumes over an in-memory slice.
- **`store_reduce`** (`../store_reduce`): `store_reduce::ObjectProvider`;
  `store_reduce::event_by_ordinal(provider, ordinal) -> Result<Option<store_objects::Event>,
  ReduceError>`; and the additive `store_reduce::state_view(provider, state:
  Option<&store_objects::StateRef>, target) -> Result<store_reduce::StateView, ReduceError>`
  whose `StateView` carries `legacy_partial` (whether the state is the `unknown` legacy
  sentinel), `prompt` (the resolved prompt body, empty for an absent or legacy state),
  `generated_tree` (`Option<String>` root hash for the target), and `tree_objects` (the
  target's tree root and subtrees, keyed by name). This module reads per-event state through
  `state_view`, never by hand-walking module-states.
- **`store_objects`** (`../store_objects`): `store_objects::Event` (fields `module`,
  `target: Option<String>`, `ordinal`, `timestamp`, `state_before: Option<StateRef>`,
  `state_after: Option<StateRef>`, `payload: EventPayload`), the `EventPayload` enum
  (`Gen`, `Reword`, `Reconcile`, `Move`, `Derivation`, `Audit`, `Revert`, `Legacy`), the
  `GenMode` enum inside `Gen` (`Full`, `Incremental`, `Force`), `StateRef`, and `LegacyFields`
  inside `Legacy`, whose `original_line: String` (`originalLine`) is the object name of the
  blob holding the original journal line verbatim.
- **`store_tree`** (`../store_tree`): `store_tree::diff_trees(old_root: Option<&str>,
  new_root: Option<&str>, objects: &BTreeMap<String, store_tree::Tree>) ->
  Result<Vec<store_tree::TreeChange>, StoreTreeError>` with `TreeChange` variants `Added {
  path, .. }`, `Removed { path, .. }`, `Modified { path, .. }`. Used to derive files touched.
- **`gen_prompt_diff`** (`../gen_prompt_diff`): `compute_prompt_diff(prior_body:
  Option<&str>, body: &str) -> String`, the exact pure function the retired journal writer
  recorded each entry's prompt diff with. `render_prompt_diff` reuses it verbatim.
- **`store_hash`** (`../store_hash`): `store_hash::verify_object(name: &str, bytes: &[u8]) ->
  Result<store_hash::VerifiedObject, store_hash::VerifyError>` verifies an object's envelope
  bytes against its name and yields a `store_hash::VerifiedObject` with public fields `kind:
  store_hash::ObjectKind` and `payload: Vec<u8>`; `store_hash::ObjectKind::Blob` is the blob
  kind. `render_prompt_diff` uses `verify_object` to read the exact payload bytes of a legacy
  event's original-line blob from the provider; it never hand-rolls the envelope framing or the
  object naming.
- **`serde_json`**: the standard JSON parser, brought in only so `render_prompt_diff` can parse
  a legacy event's stored journal line into a `serde_json::Value` and read its `promptDiff`
  field. This module parses no other JSON and never re-encodes store bytes.

## The carried pure renderers (unchanged)

`mode_str(mode: JournalMode) -> &'static str`, `format_blame_row(entry: &BlameLine) ->
String`, and `why_line(prompt_diff: &str) -> String` are carried byte-identical from the
committed `blame_render`, including `format_blame_row`'s two-space separators and `why_line`'s
`initial generation` fallback. They are the pinned surface the CLI and LSP consume.

## The carried journal-era gen renderer (`render_blame_gen`)

`render_blame_gen(entries: &[schemas_journal::JournalEntry], gen: i64) -> BlameGenRender` is the
journal-era single-gen summary renderer, carried byte-identical from the committed `blame_render`.
It is preserved exactly for the currently generated `cmd_blame_io`, which calls it over an
in-memory slice of journal entries until that shell takes its store switch gen; it is neither a
stub nor a delegation to `render_gen`, and it never reads the store. Its `BlameGenRender` is the
same struct the store-era `render_gen` returns.

Find the first entry in `entries` whose `gen` equals the requested `gen`. When no entry matches,
return `BlameGenRender { text: format!("napl blame: no journal entry for gen #{gen}"), exit_code:
1 }`, the text exactly `napl blame: no journal entry for gen #{gen}` with the requested number,
the same not-found bytes `not_found_gen_render` produces. When an entry matches, build the text as
a sequence of lines joined by single newlines (`\n`) with no trailing newline and `exit_code: 0`,
in order:

1. `gen #{gen}  {timestamp}  {module} ({target})  mode: {mode}`, the entry's `gen`, `timestamp`,
   `module`, `target`, and `mode_str(entry.mode)`, two spaces between the segments and the target
   in parentheses.
2. an empty line. 3. `prompt edit:`. 4. the prompt-diff block: if `entry.prompt_diff` is empty
   after trimming surrounding whitespace, a single line `  initial generation` (two leading
   spaces); otherwise split `entry.prompt_diff` on `\n` and emit one line per piece, each prefixed
   with two spaces (so a trailing newline in the diff yields a final two-space line).
5. an empty line. 6. `files touched:`. 7. the files block: if `entry.files` is empty, a single
   line `  (none)` (two leading spaces); otherwise one line per file, each `  {path}` (two leading
   spaces then the file's `path`).

For an entry with `gen = 1`, `timestamp = "2026-07-24T00:00:00.000Z"`, `module = "greeting"`,
`target = "typescript"`, `mode = Full`, an empty `prompt_diff`, and no files, the text is exactly
`gen #1  2026-07-24T00:00:00.000Z  greeting (typescript)  mode: full\n\nprompt edit:\n  initial generation\n\nfiles touched:\n  (none)`.
The shell prints this text with a single trailing newline and exits with `exit_code`. This
journal-era renderer and its two dedicated frontmatter cases are exactly the surface the
retirement marker at the end of this prompt deletes once `cmd_blame_io` has switched.

## R-C: the store event nature to mode label

`render_gen`'s summary header prints `mode: {label}`. The store event has no `JournalMode`;
its nature is the `EventPayload` kind and, inside `Gen`, a `GenMode`. Map the event to the
label with this total, panic-free mapping, an exhaustive match over `EventPayload`:

- `Gen` with `GenMode::Full` -> `full`.
- `Gen` with `GenMode::Incremental` -> `incremental`.
- `Gen` with `GenMode::Force` -> `full`. Historical precedent: journal-era `--force` gens
  recorded mode `full` (gen 287 evidence); the store's `Force` gen mode renders the same
  `full` label so a forced gen's summary is unchanged.
- `Reconcile` -> `reconcile`. `Move` -> `move`. These preserve the pre-store `mode_str`
  labels for the reconcile and move natures.
- `Reword` -> `reword`; `Derivation` -> `derivation`; `Audit` -> `audit`; `Revert` ->
  `revert`; `Legacy` -> `legacy`. These kinds have no pre-store `JournalMode` precedent, so
  the label is the payload kind lowercased verbatim. This is new, additive behavior; it
  cannot collide with a pre-C5 golden because these kinds never appear in pre-store-era
  histories.

Express this as a private `store_mode_label(payload: &store_objects::EventPayload) ->
&'static str` (or an owned `String` for the lowercased-kind arm), exhaustive so every current
and future variant is handled and no gen summary panics.

## R-B: render_gen and files touched

`render_gen(provider, ordinal) -> Result<Option<BlameGenRender>, String>` reconstructs the
single-gen summary the pre-store `render_blame_gen` produced, from the store rather than a
`JournalEntry`. `BlameGenRender { text: String, exit_code: i32 }` is carried unchanged.

- Load the event with `event_by_ordinal(provider, ordinal)`. `Ok(None)` (no event at that
  ordinal) makes `render_gen` return `Ok(None)`, the exact seam shape `cmd_blame_io` declares:
  `render_gen` does not fabricate the missing-gen summary, it reports the absence and lets the
  shell render the text. Every `store_reduce::ReduceError` this function surfaces, from this load
  or from the two `state_view` resolutions below, is returned as its `Display` string, rendered
  via the error's `Display` implementation and never its `Debug` formatting.
- **The not-found summary (`not_found_gen_render`).** Expose a public
  `not_found_gen_render(ordinal: u64) -> BlameGenRender` returning
  `BlameGenRender { text: format!("napl blame: no journal entry for gen #{ordinal}"),
  exit_code: 1 }`, byte-identical to the committed pre-store missing-gen render (matched to the
  sanctioned gen goldens). This item is the single home of the not-found bytes: `render_gen`
  returns `Ok(None)` on a missing event and `cmd_blame_io` renders this item's `text` and returns
  its `exit_code`, so the seam is pinned without duplicating the string in two modules.
- For a present event, build the summary text as the pre-store `render_blame_gen` did, a
  sequence of `\n`-joined lines with no trailing newline and `exit_code: 0`:
  1. `gen #{ordinal}  {timestamp}  {module} ({target})  mode: {label}`, the event's
     `ordinal`, `timestamp`, `module`, its `target` (the `Option<String>`; for a
     module-scoped event it is present), and `store_mode_label(&event.payload)`, two spaces
     between segments and the target in parentheses.
  2. an empty line. 3. `prompt edit:`. 4. the prompt-diff block (below).
  5. an empty line. 6. `files touched:`. 7. the files block (below).
- **Files touched (R-B).** Resolve the event's two states with
  `state_view(provider, event.state_before.as_ref(), target)` and `state_view(provider,
  event.state_after.as_ref(), target)`, where `target` is the event's target. Merge their
  `tree_objects` maps into one object map, and call `store_tree::diff_trees(before.generated_tree
  .as_deref(), after.generated_tree.as_deref(), &merged)`. Each returned `TreeChange` names one
  touched path (`Added`/`Removed`/`Modified` all expose `path`); collect the paths in
  `diff_trees`'s own emission order. If the collected list is empty, emit the single line `  (none)`
  (two leading spaces); otherwise one line per path, each `  {path}` (two leading spaces), the
  same shape the pre-store files block used. A legacy or unknown state yields a `StateView` with
  `generated_tree` `None` and empty `tree_objects`, so `diff_trees(None, ...)` still runs and the
  block degrades to the added-from-nothing or empty view rather than failing. A
  `store_tree::StoreTreeError` from `diff_trees` is returned as its `Display` string, rendered
  via the error's `Display` implementation and never its `Debug` formatting.
- **Prompt-edit block (step 4).** Feed this block the string `render_prompt_diff(provider,
  ordinal)` produces for the same ordinal, then render it exactly as the pre-store block did: if
  the string is empty after trimming surrounding whitespace, emit the single line
  `  initial generation` (two leading spaces); otherwise split it on `\n` and emit one line per
  piece, each prefixed with two spaces (so a trailing newline in the diff yields a final
  two-space line). Because `render_prompt_diff` reconstructs the string with the identical
  `compute_prompt_diff` the journal writer used, the rendered block is byte-identical to the
  pre-store `napl blame --gen` prompt-edit block.

## R-A: render_prompt_diff

`render_prompt_diff(provider, ordinal) -> Result<String, String>` renders one gen's prompt-diff
string in the journal's prompt-diff format, reconstructed from the store with the identical pure
function the retired journal writer recorded each entry's prompt diff with. The retired journal
writer (`cmd_gen_io`) recorded each entry's prompt diff as
`gen_prompt_diff::compute_prompt_diff(prior_body, body)`; this reconstruction reuses that same
function over the before and after prompt bodies the store resolves, so the reconstructed string
is byte-identical to the journal-era `promptDiff` by construction. It is NOT
`text_diff::unified_diff`, whose line model differs (it drops a body's trailing empty line and
shifts the hunk headers), so this variant never calls `text_diff` for this string and does not
depend on it. One event kind is not reconstructed at all: an `EventPayload::Legacy` event carries
no post-migration before and after prompt bodies, so its recorded prompt-diff is recovered
verbatim from the stored journal line the event names, as the first step below. This module owns
the entire prompt-diff production, legacy included; no other module reads a legacy event's
recorded prompt-diff.

Steps, in order:

- Load the event with `event_by_ordinal(provider, ordinal)`, mapping a
  `store_reduce::ReduceError` to its `Display` string as the `Err`, rendered via the error's
  `Display` implementation and never its `Debug` formatting; the `state_view` resolutions below
  map their `store_reduce::ReduceError` the same way. `Ok(None)` (no event at that
  ordinal) yields `Ok(String::new())`, the empty string the pre-store command returned when no
  prompt diff exists.
- If the event's `payload` is `EventPayload::Legacy(fields)`, recover the recorded prompt-diff
  verbatim from the stored journal line rather than reconstructing it (the legacy recovery below),
  and return that result. A legacy event never reaches the `state_view` resolution.
- Otherwise take the event's target as `event.target.as_deref().unwrap_or("")`. `state_view`'s
  prompt body is state-level and does not depend on the target, so a targetless event still
  resolves its prompt bodies. Resolve `before = state_view(provider, event.state_before.as_ref(),
  target)?` and `after = state_view(provider, event.state_after.as_ref(), target)?`.
- If either resolved view reports `legacy_partial` (a non-legacy event whose prior or successor
  state is the migrated `unknown` sentinel, so there is no committed prompt body to diff), return
  `Ok(String::new())`: the only event carrying a recoverable legacy prompt-diff is the `Legacy`
  event handled in the previous step.
- Form the prior body as `None` when the event has no `state_before` (an added-from-nothing gen
  diffs against no prior, exactly as the journal writer did, so `compute_prompt_diff` returns the
  empty string), and `Some(before.prompt.as_str())` when `state_before` is present.
- Return `Ok(gen_prompt_diff::compute_prompt_diff(prior, &after.prompt))`.

For a non-legacy event this is byte-identical to the journal-era `promptDiff` because it is the
identical pure function on the identical prompt bodies, so no blame golden needs a prompt-diff
rewrite.

**The legacy recovery.** For an `EventPayload::Legacy(fields)` event, the recorded prompt-diff
lives verbatim in the stored journal line the event names, so recover it rather than recompute it.
Read the blob named by `fields.original_line` through the provider: fetch its envelope bytes with
`provider.object_bytes(&fields.original_line)`, verify them with
`store_hash::verify_object(&fields.original_line, &bytes)`, and confirm the verified `kind` is
`store_hash::ObjectKind::Blob`. A name the provider does not hold, bytes that fail verification, or
a non-blob kind is a store read failure returned on the function's `Err` path, never a panic; a
`store_hash::VerifyError` from that verification is rendered as its `Display` string, via the
error's `Display` implementation and never its `Debug` formatting. Parse the verified `payload` bytes as one `serde_json::Value`; a parse failure (the
stored line is not syntactically valid JSON) takes the same `Err` path, its message the parse
error's `to_string()`, never a panic. From a parsed JSON object, take the `promptDiff` field: when
it is present as a string, return `Ok` of that string verbatim, byte-for-byte as recorded, the
empty string included; when the field is absent or is not a string, return `Ok(String::new())`.
This verbatim recovery reproduces the legacy line's recorded `promptDiff` exactly, so it needs no
diff computation and never calls `compute_prompt_diff`.

## Test and code discipline

Give the store variant a real corpus over an in-memory `store_reduce::ObjectProvider` (the
reducer's own fixture pattern). The frontmatter suite is a contract, not a sketch. Each case in
it is realized by its own dedicated test function that exercises only that case, so the number
of dedicated tests is at least the number of frontmatter cases. Never fold two or more cases
into one shared test, and a single test that loops over a table of inputs never counts as the
dedicated test any of those inputs requires: such a combined test may exist only as an extra.
Cases that differ only in their input while sharing a shape are still distinct cases, each owed
its own dedicated test.

The frontmatter corpus pins the `store_mode_label` mapping directly: each case hands the mapping
one `store_objects::EventPayload` shape (a `Gen` with each `GenMode`, and one of each remaining
kind) and asserts the returned label verbatim. Enumerate the ten label cases, each owed its own
dedicated verbatim test asserting the exact literal: `full` for a `Gen` `Full`, `incremental`
for a `Gen` `Incremental`, `full` for a `Gen` `Force` (distinct from the `Full` case though it
shares the `full` literal, because it pins that a forced gen collapses to `full`), `reconcile`
for `Reconcile`, `move` for `Move`, `reword` for `Reword`, `derivation` for `Derivation`, `audit`
for `Audit`, `revert` for `Revert`, and `legacy` for `Legacy`. Never assert one label where a
case pins another, and never let the `Force`-to-`full` case and the `Full`-to-`full` case
discharge one another: each hands its own `GenMode` and pins that that mode yields `full`.

Beyond the mapping corpus, the crate carries dedicated named tests over an in-memory provider
fixture, each named for what it pins and never counted as, nor substituted for, any mapping
case's dedicated test:

- The not-found render: two dedicated tests that never discharge one another. One hands
  `render_gen` an ordinal with no committed event and asserts it returns `Ok(None)`, the seam
  shape, with no fabricated summary. The other calls `not_found_gen_render(ordinal)` and asserts
  the exact text `napl blame: no journal entry for gen #{ordinal}` and `exit_code` `1`, the
  not-found bytes transcribed from the committed pre-store render.
- The files-touched list: a two-snapshot fixture whose before and after generated trees differ,
  asserting `render_gen`'s files block names exactly the touched paths the fixture determines,
  in `store_tree::diff_trees`'s own emission order, each on its own two-space-prefixed line; and
  a separate fixture with no tree change asserting the single `  (none)` line. The paths are the
  fixture's own tree entry names, transcribed from the fixture, never a hash.
- The prompt-diff reconstruction: a fixture whose before and after prompt bodies differ,
  asserting `render_prompt_diff` returns exactly
  `gen_prompt_diff::compute_prompt_diff(Some(before_body), after_body)` computed in the test over
  the fixture's own before and after bodies, never a transcribed diff string and never a
  transcribed hash. A separate added-from-nothing case (an event with no `state_before`) asserts
  the empty string.
- The legacy prompt-diff extraction: a dedicated case, `render_prompt_diff_extracts_legacy_prompt_diff`,
  builds an in-memory provider holding one `EventPayload::Legacy` event whose `original_line`
  names a blob the fixture builder writes from a verbatim journal-line JSON string whose
  `promptDiff` field carries a sample unified-diff hunk (an `@@ ... @@` header line and its `+` and
  `-` body lines). It asserts `render_prompt_diff` returns exactly that `promptDiff` string,
  byte-for-byte, with the blob referenced only through the fixture builder so no object name is
  transcribed. This case pins that the legacy prompt-diff is recovered verbatim from the stored
  line rather than recomputed; it and the added-from-nothing case are distinct routes through
  `render_prompt_diff` that never discharge one another nor the differing-bodies case.

Inside a case's dedicated test, hand the code exactly the inputs that case names and assert its
pinned expectation verbatim: the exact label or the exact `text`/`exit_code`, never a shorter or
more convenient stand-in, never a re-derivation of a value the case pins as a literal, and never
a weakening of a pinned equality into an `is_ok`, a membership, or a length-only check. The
carried pure renderers keep their committed byte pins and their own dedicated tests
(`format_blame_row`'s two-space row, `why_line`'s `initial generation` fallback and its
first-added-line path, `mode_str`'s four labels). The carried journal-era `render_blame_gen`
keeps its two committed dedicated tests, retained under their existing names: rendering a missing
gen returns the not-found text `napl blame: no journal entry for gen #9` with `exit_code` `1`, and
rendering an initial full gen with no files returns the exact initial-generation summary text with
`exit_code` `0`. These two journal-era cases drive `render_blame_gen` over an in-memory
`JournalEntry` slice and never discharge, nor are discharged by, the store-era `render_gen`
not-found case (which asserts `Ok(None)` over the store provider) or the store-era files-touched
case: the two eras are distinct routes to the summary and each is pinned on its own path.

Write no explanatory line or block comments in the generated code, and no doc comment on any
private item. `render_gen`, `render_prompt_diff`, `not_found_gen_render`, `BlameGenRender`, the carried
journal-era `render_blame_gen`, and the carried `mode_str`, `format_blame_row`, and `why_line` are
the public surface, each carrying a `///` doc comment restating its contract; a public struct field
carries a `///` doc comment only where its name alone does not convey the contract. The generated Rust carries no crate-level or module-level
`//!` doc-comment anywhere, and zero ordinary code comments: no `//` line comments and no
`/* */` block comments anywhere, in runtime code or tests. Use no em dashes anywhere in the
generated code, including inside string literals and doc comments, except where a carried pinned
string already contains one. The code must be self-explanatory; every other explanation of how
or why the code works is omitted rather than written as a comment.

## RETIREMENT MARKER (post-C4 slice)

After `cmd_blame_io` switches to the store seams and before regen-all, the scheduled retirement
slice edits this prompt to delete exactly the journal-era-only surface this additive form carries,
and nothing else:

- the function `render_blame_gen(entries: &[schemas_journal::JournalEntry], gen: i64) ->
  BlameGenRender` and its dedicated section above;
- the two retained journal-era frontmatter cases `rendering a missing gen exits one with a
  not-found message` and `rendering an initial full gen with no files`, together with their two
  dedicated tests.

The carried pure renderers `mode_str`, `format_blame_row`, `why_line`, the `BlameGenRender` struct,
and their frontmatter cases (`mode_str maps every journal mode to its lowercase label`, `a blame
row is two-space separated`, `why_line is initial generation for an empty diff`, `why_line reports
the first added prompt line`) are carried by the store variant design and survive retirement, so
the `blame` and `schemas_journal` dependencies remain (`mode_str` still maps `JournalMode` and the
carried renderers stay the LSP and CLI surface). The store-era `render_gen`, `render_prompt_diff`,
`not_found_gen_render`, and `store_mode_label`, and every store-era frontmatter case and named test,
are the permanent surface and are never removed.
