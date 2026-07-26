# The `napl blame` command over the content-addressed store

This module is the store-backed command shell for `napl blame`: git-blame-style line
history for a generated file. It replaces the journal-reading shell: where the old command
read `journal.jsonl` and drove `schemas_journal::file_history`, this variant reads the
generated file's history through the store's derived-view reducer (tree-diff history at each
snapshot, the event committed at each ordinal, and that event's prompt diff), then either
prints a single gen's summary or blames a file line by line by reconstructing each line's
origin from the store history and the file's current contents. Every path reads the real
filesystem or the store, so this is an **I/O shell**, not a pure module: it declares no
given/expect corpus. Its behavior is pinned by the conformance suite (the blame scenarios)
and its printed lines, ordering, and exit codes must remain byte-compatible with what the
pre-store command produced, preserved via the sanctioned blame goldens.

The one error-carrying I/O operation returns `Result<i32, String>` where the `String` is the
bare error message. The CLI shell that wraps this module maps that string into its own error
type unchanged: a store-read failure is the string the store query returns, and a file-read
failure is the I/O error's display (`to_string`), with no prefix or wrapping. Every
user-facing `napl blame:` diagnostic is not an error return: it is printed to standard
output and the function returns an exit code.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned by the
toolchain. Leave it alone. Create this module as its own member crate in a subdirectory
named `cmd_blame_io/`: `cmd_blame_io/Cargo.toml` (package name `cmd_blame_io`) and
`cmd_blame_io/src/lib.rs`. Touch nothing outside `cmd_blame_io/`. Ensure `cargo test`
passes from the workspace root before finishing. Add no external dependencies.

## The store handle and the injected store seams

Resolve the store root from `paths_core` and open a read provider with
`store_io::DiskProvider::open(store_root)`, which implements `store_reduce::ObjectProvider`.
This module reads the store only; it never writes. Three resolutions this command needs are
store-variant capabilities of sibling modules that are not yet a single reducer query, so
they are passed in as function references and their exact signatures are verified at gen time
against the authored sibling variants (PIN-AT-GEN):

- **The owner resolver** `resolve_owner: &dyn Fn(&str) -> Result<Option<(String, String)>,
  String>` maps a generated file's relative path to the `(module, target)` whose head
  generated tree carries it, `Ok(None)` when no head module owns the path. Trees are per
  module and per target in the store, so the reducer's `file_history` query is named by
  module and target; this seam performs that resolution over HEAD. This is the store analog
  of "the blame consumer resolves a file to its owning module."
- **The gen-summary renderer** `render_gen: &dyn Fn(u64) -> Result<Option<BlameGenRender>,
  String>` renders a single gen's summary from the event committed at that ordinal,
  `Ok(None)` when no event was committed at that ordinal. The wrapping CLI builds it over the
  `blame_render` store variant reading `store_reduce::event_by_ordinal`.
- **The prompt-diff renderer** `render_prompt_diff: &dyn Fn(u64) -> Result<String, String>`
  renders the one gen's prompt-diff string in the journal's prompt-diff format from the event
  committed at that ordinal. Every prompt-diff case lives entirely inside this seam: for a
  post-migration event the `blame_render` store variant reconstructs the string from the event's
  before and after prompt blobs, and for a legacy event the same `render_prompt_diff` reads the
  original-line blob the event names and returns its recorded `promptDiff` verbatim. The empty
  string is returned when no prompt diff exists. The exact production, legacy included, is the
  `blame_render` store variant's own contract and is gen-verified against it, PIN-AT-GEN: this
  shell only injects and calls the seam, never reads an event body, and never spells the
  prompt-diff bytes itself. This is the string `blame_render::why_line` consumes and the string a
  `blame::BlameSourceEntry` carries.

Assembling these three as sibling store-variant dependencies keeps this shell from
reimplementing tree-diff history, event materialization, or prompt-diff rendering.

## Builds on other modules of this workspace

Use each module's public API. Do not reimplement its types or logic, and do not depend on any
hand-written crate.

- **`paths_core`** (`../paths_core`): `resolve_paths(root: &Path) -> NaplPaths` resolves the
  project paths, the store variant exposing the store root. `rel_to(root: &Path, path: &Path)
  -> String` renders a path relative to `root` in posix form. The store-root accessor name is
  verified at gen time (PIN-AT-GEN).
- **`store_io`** (`../store_io`): `store_io::DiskProvider::open(root: &Path) -> DiskProvider`
  opens the on-disk read provider implementing `store_reduce::ObjectProvider`.
- **`store_reduce`** (`../store_reduce`): the `ObjectProvider` trait, and the queries
  `store_reduce::file_history<P: ObjectProvider>(provider: &P, module: &str, target: &str,
  path: &str) -> Result<Vec<store_reduce::FileHistoryEntry>, ReduceError>` (tree-diff history
  for one generated path, head-first), where `path` is the **target-relative** tree path the
  target's generated tree keys its entries by, not the workspace-relative `.napl/src/{target}/...`
  path; whose `FileHistoryEntry` carries `seq: u64` (the
  ordinal that committed the change), `old_hash: Option<String>` (the path's blob name before
  the change, absent for an added step), and `new_hash: Option<String>` (the path's blob name
  after the change, absent for a removed step); and `store_reduce::event_by_ordinal<P:
  ObjectProvider>(provider: &P, ordinal: u64) -> Result<Option<store_objects::Event>,
  ReduceError>`, called directly to read the timestamp and module the event at a `seq` records,
  and `store_reduce::prompt_diff_of` which backs the injected `render_gen` and
  `render_prompt_diff` seams. The `seq` of a `FileHistoryEntry` is the global ordinal, so it
  is the store's gen number for that change. The provider's `object_bytes(&self, hash: &str) ->
  Option<Vec<u8>>` returns an object's full envelope bytes, which this module verifies through
  `store_hash::verify_object` to read a blob's exact content when reconstructing a patch.
- **`store_objects`** (`../store_objects`): `store_objects::Event` and its payload types,
  referenced only where the injected seams surface an event; this module reads no event body
  directly.
- **`store_hash`** (`../store_hash`): `store_hash::verify_object(name: &str, bytes: &[u8]) ->
  Result<store_hash::VerifiedObject, store_hash::VerifyError>` verifies an object's envelope
  bytes against its name and yields a `store_hash::VerifiedObject` with public fields `kind:
  store_hash::ObjectKind` and `payload: Vec<u8>`; `store_hash::ObjectKind::Blob` is the blob
  kind. This module uses `verify_object` to read a blob's exact payload bytes from the provider
  when it reconstructs a file's per-gen patch; it never hand-rolls the envelope framing or the
  SHA-256 naming and never reimplements the reducer's private read gate.
- **`text_diff`** (`../text_diff`): `text_diff::unified_diff(before: &str, after: &str) ->
  String` is the exact function `schemas_journal::file_patch` delegated to when the journal
  recorded a file's per-gen patch, so reconstructing a patch as `unified_diff(old, new)` over the
  same before and after blob contents reproduces the journal patch byte for byte. This module
  never reimplements diffing.
- **`blame`** (`../blame`): `BlameSourceEntry` is one recorded generation touching a file, with
  public fields `gen: i64`, `timestamp: String`, `module: String`, `patch: String` (the
  unified-diff patch that generation applied to the file), and `prompt_diff: String` (the diff of
  the prompt body at that generation). `blame_file(history: &[BlameSourceEntry], current_content:
  &str) -> Vec<BlameLine>` attributes each line of the current content to the gen that last wrote
  it; it sorts a copy of `history` ascending by `gen` and folds each entry's `patch`, so it drives
  the exact pre-store line attribution and is robust to the order the history is supplied in.
  `BlameLine` has public fields `line: usize`, `gen: i64`, `timestamp: String`, `module: String`,
  and `text: String`. This module builds the `Vec<BlameSourceEntry>` from the store history and
  calls `blame_file` unchanged; it never reimplements line attribution and never reshapes
  `BlameSourceEntry`, which keeps the committed five-field shape.
- **`blame_render`** (`../blame_render`): `format_blame_row(entry: &BlameLine) -> String`
  renders one blame row. `why_line(prompt_diff: &str) -> String` renders the one-line reason
  for a gen. `BlameGenRender` has public fields `text: String` and `exit_code: i32` and is
  produced by the injected `render_gen` seam over the store event.

## The blame arguments

Define the public argument struct exactly as the caller constructs it, with a lifetime for
the borrowed file path:

    pub struct BlameArgs<'a> {
        pub file: Option<&'a str>,
        pub line: Option<usize>,
        pub gen: Option<i64>,
        pub verbose: bool,
    }

`file` is the generated file path (relative or absolute); `line` restricts output to a single
1-based line; `gen` prints a single gen's summary instead of blaming a file; `verbose` also
shows the prompt edit that caused each line.

## Normalizing the file argument

Given `root` and a file string: build a path from the string; if it is absolute, use it as
is, otherwise join it onto `root`; then render it relative to `root` with `rel_to`. Call this
the relative path.

## Assembling the store history for one file

For a workspace-relative generated path owned by `(module, target)`, build the file's blame
history as a `Vec<BlameSourceEntry>`. The reducer's `file_history` query indexes a target's own
tree, whose entries are **target-relative** (for target `rust` the tree path `greeting/src/lib.rs`
lives under `.napl/src/rust/`), so it must be given the **target-relative** tree path, not the
workspace-relative path. Form the target-relative tree path by stripping the leading
`.napl/src/{target}/` prefix from the workspace-relative `rel_path` (using the `target` the owner
resolver returned); call this the tree path. Call `file_history(provider, module, target,
tree_path)` with that target-relative tree path, which returns the path's change entries head-first
(most recent first). Passing the workspace-relative `rel_path` here would compare against
target-tree entries that never carry the `.napl/src/{target}/` prefix and return an empty history
for a valid generated file, so the strip is load-bearing. Retain the workspace-relative `rel_path`
unchanged for the on-disk file read and for every pinned `napl blame:` diagnostic. `blame::blame_file`
sorts a copy of the
history ascending by `gen` before folding, so it is robust to the supplied order; nonetheless
assemble the history oldest-first, the reverse of `file_history`'s head-first order, matching the
ascending per-gen order the journal's `file_history` produced, so the assembled vector reads in
the same direction the pre-store history did. This ordering is pinned by a dedicated assembly test
below.

For each `FileHistoryEntry`, reconstruct a truthful `BlameSourceEntry` with the committed
five-field shape, never a two-field stand-in:

- `gen` is the entry's `seq` narrowed to `i64`, the store's gen number for that change.
- `patch` is `text_diff::unified_diff(old_content, new_content)`, where `old_content` is the blob
  content named by the entry's `old_hash` (the empty string when `old_hash` is `None`, an
  added-from-nothing step) and `new_content` is the blob content named by the entry's `new_hash`
  (the empty string when `new_hash` is `None`, a removed step). Resolve a blob name to its content
  by fetching its envelope bytes with `provider.object_bytes(name)`, verifying them with
  `store_hash::verify_object(name, &bytes)`, confirming the verified `kind` is
  `store_hash::ObjectKind::Blob`, and reading the verified `payload` bytes as a UTF-8 string. A
  name the provider does not hold, bytes that do not verify, or a non-blob kind is a store read
  failure returned as its message. Because `schemas_journal::file_patch` delegated to exactly this
  `text_diff::unified_diff` over the same before and after contents, the reconstructed patch is
  byte-identical to the journal patch that generation recorded.
- `timestamp` and `module` come from `event_by_ordinal(seq)`: read the event committed at that
  ordinal and take its `timestamp` and `module` verbatim. When no event is committed at that
  ordinal (`Ok(None)`), use the empty string for each, so a historyless step degrades rather than
  fails.
- `prompt_diff` is `render_prompt_diff(seq)`, the injected seam, empty when no prompt diff exists;
  for a legacy event `render_prompt_diff` itself recovers the recorded `promptDiff` from the
  original-line blob, so this shell reads only the seam's returned string and never the event body.

A store error from any query, or a blob read failure, is returned as its `Display` string,
rendered via the error's `Display` implementation and never its `Debug` formatting; this covers a
`store_reduce::ReduceError` from any reducer query and a `store_hash::VerifyError` from a blob's
verification alike. This
history is the store-derived equivalent of the journal's per-gen file history: its patches are
byte-reconstructed from the exact stored blobs, its timestamps and modules are read from the
committed events, and its prompt diffs come through the render seam, so `blame_file` drives it to
the same `BlameLine` output the pre-store command produced.

## The assembly reconstruction test

Factor the history assembly above into a private helper that takes the provider, the module, the
target, the target-relative tree path, and the injected `render_prompt_diff`, so it is testable
without the filesystem. The crate carries a dedicated unit test that drives this helper over an
in-memory `store_reduce::ObjectProvider` built entirely from the real upstream `store_objects`,
`store_tree`, and `store_hash` builders (the same in-memory provider pattern the reducer's own
corpus uses, so no object name is transcribed), over a two-snapshot fixture in which one generated
path changed across two gens. A separate dedicated path-namespace test pins the strip: it starts
from a workspace-relative file path of the form `.napl/src/{target}/{tree_path}`, derives the
target-relative tree path by stripping the `.napl/src/{target}/` prefix, and asserts that the
history assembled with the target-relative tree path is non-empty for a generated file the fixture
records while the same query over the un-stripped workspace-relative path returns an empty history,
proving the two path forms are distinct and only the target-relative form drives `file_history`. The
two-snapshot test asserts, verbatim and not by a narrower stand-in: that the assembled history has
one `BlameSourceEntry` per change entry; that each entry's `patch` equals
`text_diff::unified_diff(old_content, new_content)` computed from the same before and after blob
contents the fixture published (never a transcribed patch string); that each entry's `timestamp`
and `module` equal the values the event at that `seq` records; that each entry's `gen` equals its
`seq`; and that the assembled vector is ordered oldest-first (ascending `gen`), the reverse of the
head-first order `file_history` returns. This is the dedicated case pinning the reconstructed shape
and the assembly order; it is a named supplemental test and is never counted against the conformance
blame scenarios, which pin the end-to-end printed output.

## `run(root, args, resolve_owner, render_gen, render_prompt_diff) -> Result<i32, String>`

`run(root: &std::path::Path, args: &BlameArgs, resolve_owner: &dyn Fn(&str) ->
Result<Option<(String, String)>, String>, render_gen: &dyn Fn(u64) ->
Result<Option<BlameGenRender>, String>, render_prompt_diff: &dyn Fn(u64) -> Result<String,
String>) -> Result<i32, String>`. Run blame. Resolve the paths and open the provider first.
Proceed in exactly this order.

1. Determine whether the store holds any recorded history, using the reducer's committed
   event lookup rather than walking the object graph: query `event_by_ordinal(provider, 1)`.
   Event ordinals are global and monotonic beginning at 1 (`store_objects` rejects an ordinal
   below 1), so the first committed event, when any exists, is the event at ordinal 1. The
   store holds recorded history exactly when this query returns `Ok(Some(_))`; it returns
   `Ok(None)` both when there is no HEAD and when HEAD carries only the genesis sentinel event
   head so no gen was ever committed (a current-state-only store), which are the two no-history
   cases the pre-store guard covered. Map a `store_reduce::ReduceError` to its `Display` string,
   rendered via the error's `Display` implementation and never its `Debug` formatting,
   and return it as the `Err`. When the query is `Ok(None)`, the store has no recorded history:
   print exactly this line (it contains an em dash, and backticks around `napl gen`), and return
   `Ok(1)`:

        napl blame: no gen journal found — run `napl gen` to start recording line history.

   This is the store analog of the old "no journal entries" guard, and its message is
   preserved verbatim. A dedicated unit test over the in-memory provider pins all three guard
   outcomes as distinct cases that never discharge one another: a provider with no HEAD prints
   the guard line and returns `Ok(1)`; a current-state-only provider whose only module carries
   the genesis sentinel event head (so `event_by_ordinal(provider, 1)` is `Ok(None)`) prints the
   same guard line and returns `Ok(1)`; and a provider with at least one committed event at
   ordinal 1 passes the guard and proceeds to the next step.

2. If `args.gen` is `Some(gen)`, render it with `render_gen(gen as u64)`. When it is
   `Some(render)`, print the render's `text` on its own line and return `Ok` of the render's
   `exit_code`. When it is `None` (no event at that ordinal), render the same not-found summary
   the pre-store command produced for a missing gen and print it, returning its exit code
   (the `blame_render` store variant owns that exact text, matched to the sanctioned gen
   goldens).

3. If `args.file` is `None`, print exactly this line and return `Ok(1)`:

        napl blame: provide a generated file path, or --gen <n>.

4. Normalize the file argument (as above) into the relative path. Resolve its owner with
   `resolve_owner(&rel_path)`. When it is `None`, or when the assembled store history for the
   owned path is empty, print exactly this line with the relative path substituted (it
   contains an em dash), and return `Ok(1)`:

        napl blame: no journal history for {rel_path} — is it a generated file under .napl/src/?

5. Form the absolute path by joining `root` with the relative path. If it does not exist on
   disk, print exactly this line with the relative path substituted, and return `Ok(1)`:

        napl blame: file not found on disk: {rel_path}

6. Read the file's contents, returning the I/O error's display string on failure. Blame it
   with `blame_file(&history, &content)`, giving the blamed lines, where `history` is the
   store history assembled above.

7. Select the rows to print: if `args.line` is `Some(line)`, keep only the blamed lines whose
   `line` equals it; otherwise keep every blamed line. If `args.line` is `Some(line)` and no
   rows were selected, print exactly this line with `line`, the relative path, and the total
   blamed line count substituted, and return `Ok(1)`:

        napl blame: line {line} is out of range for {rel_path} ({count} line(s)).

8. Print the selected rows. Keep a set of gen numbers already explained, starting empty. For
   each selected row in order: print `format_blame_row(row)` on its own line. Then, only when
   `args.verbose` is set and this row's `gen` is not already in the explained set, add its
   `gen` to the explained set, obtain the prompt diff for this row's gen with
   `render_prompt_diff(row.gen as u64)` (the empty string when there is none), and print
   exactly this line (four leading spaces before `why`), with the row's `gen` and
   `why_line(prompt_diff)` substituted:

        why (gen #{gen}): {why_line}

9. Return `Ok(0)`.

## The pinned diagnostic strings

The `napl blame:` diagnostics this module prints are the observable contract the blame
scenarios pin, each transcribed byte for byte, including the two em dashes preserved verbatim
from the pre-store command:

- `napl blame: no gen journal found — run ` then a backtick `napl gen` backtick then ` to
  start recording line history.`
- `napl blame: provide a generated file path, or --gen <n>.`
- `napl blame: no journal history for {rel_path} — is it a generated file under .napl/src/?`
- `napl blame: file not found on disk: {rel_path}`
- `napl blame: line {line} is out of range for {rel_path} ({count} line(s)).`
- the verbose reason line `why (gen #{gen}): {why_line}` with four leading spaces.

## Notes to the generator

Write no explanatory line or block comments in the generated code, and no doc comment on any
private item. The crate keeps its module-level `//!` summary. Every public function and every
public type carries a `///` doc comment restating its contract; a public struct field carries
a `///` doc comment only where its name alone does not convey the contract. Beyond the module
summary and these public-item doc comments the code carries no commentary of any kind. Use no
em dashes anywhere in the generated code except inside the two pinned `napl blame:` diagnostic
strings that carry their em dash verbatim as the pinned observable contract requires.
