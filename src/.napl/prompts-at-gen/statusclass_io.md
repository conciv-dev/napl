# Per-prompt status classification across the map-to-store transition

This module carries the CLI's status classifier across the journal-and-map to
content-addressed-store transition, holding BOTH classifiers side by side during the
switch window. Each one decides a prompt's status, clean, drifted, unattributed, or
prompt-stale, and returns a `StatusEntry` the shared renderer turns into one status line.

- The JOURNAL-ERA `classify`, preserved exactly from the committed module, reads
  `map.json` records and compares `hash::content_hash` values. The currently generated
  `cmd_status_io` calls it until that shell takes its own store switch gen; it is neither
  a stub nor a delegation to the store path, and it keeps serving the pre-switch consumer
  byte-for-byte.
- The STORE-ERA `classify_at_head` reads the module's authoritative state at HEAD through
  the store's derived-view reducer and compares the on-disk files against the exact
  head-recorded blobs. `classify_at_head` is the transitional name (a dual-window artifact
  ruled by HALT-A1b); it takes the canonical name `classify` only at the retirement slice,
  after the consumer has switched. Its design is otherwise exactly the store variant's.

Both read generated files off disk to detail which one drifted, so this is an **I/O
shell**, not a pure module, and it declares no given/expect corpus of the pure kind: the
frontmatter suite below drives `classify_at_head` over in-memory store fixtures and pins
its returned `StatusEntry` for each case, and the journal-era `classify` keeps its own
committed test. The observable contract, the `StatusEntry`'s `status` and `detail`, is
pinned by the conformance suite (the status scenarios), and both classifiers produce the
byte-compatible status the pre-store classifier produced for the same project.

The pure status enum and the one-line rendering live in the separate
`statusclass_render` crate and are not redefined here. The frontmatter parse and its
error text stay in the caller; this module receives the already-parsed `module` name
and declared `targets`. The function returns `Result<StatusEntry, String>` where the
`String` is the bare I/O or store error message; the CLI shell that wraps this module
maps that string into its own error type unchanged.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned by
the toolchain, leave it alone. Create this module as its own member crate in a
subdirectory named `statusclass_io/`: `statusclass_io/Cargo.toml` (package name
`statusclass_io`) and `statusclass_io/src/lib.rs`. Touch nothing outside
`statusclass_io/`. Ensure `cargo test` passes from the workspace root before finishing.
Add no external dependencies.

## Builds on these modules of this workspace

Use each module's public API, do not reimplement its types or logic, and do not depend
on any hand-written crate. The `store_reduce` and `store_hash` modules back the store-era
`classify_at_head`; the `hash` and `schemas_map` modules back the preserved journal-era
`classify`; `statusclass_render` supplies the shared result type both return.

- **`store_reduce`** (`../store_reduce`) supplies the derived-view reducer this module
  reads the store through. It uses the read trait `store_reduce::ObjectProvider`; the
  observed-working-state struct `store_reduce::Observed` with its two `Option<String>`
  fields `prompt_blob` (serde `promptBlob`) and `generated_tree` (serde `generatedTree`);
  the classification enum `store_reduce::Classification` with its variants `Clean`,
  `NeverGenerated`, `PromptStale`, `Drifted`, `Unattributed`, `Reworded`, `Interrupted`,
  `Moved`, and `CurrentStateOnly`; the error `store_reduce::ReduceError`; and the queries
  `store_reduce::classify<P: ObjectProvider>(provider: &P, module: &str, target: &str,
  observed: &store_reduce::Observed) -> Result<store_reduce::Classification, ReduceError>`,
  `store_reduce::tree_at<P: ObjectProvider>(provider: &P, module: &str, target: &str) ->
  Result<Option<store_tree::Tree>, ReduceError>`, and
  `store_reduce::prompt_bytes_at_head<P: ObjectProvider>(provider: &P, module: &str) ->
  Result<Option<Vec<u8>>, ReduceError>`. This module answers every classification
  question through these queries and never reimplements the reducer's HEAD walk, its
  genesis-sentinel boundary, or its precedence.
- **`store_hash`** (`../store_hash`) supplies the object-naming this module uses to hash
  an on-disk file into its store blob name. It uses `store_hash::ObjectKind` (the variant
  `ObjectKind::Blob`) and `store_hash::object_name(kind: store_hash::ObjectKind, payload:
  &[u8]) -> String`. An on-disk file's store blob name is
  `store_hash::object_name(store_hash::ObjectKind::Blob, file_bytes)`; this module never
  hand-rolls a SHA-256 and never reuses the retired `hash::content_hash` scheme.
- **`statusclass_render`** (`../statusclass_render`) supplies the result type. It uses
  `store_reduce`-independent `StatusEntry` with public fields `file: String`, `status:
  FileStatus`, and `detail: String`, and the status enum `FileStatus` with variants
  `Clean`, `PromptStale`, `Drift`, and `Unattributed`. Construct these directly. The
  mapping from the reducer's richer `Classification` down to the exact `FileStatus`
  label and its `detail` text is this module's job, precisely as the reducer's own prose
  fixes ("mapping this rich classification down to the exact today-CLI label is the
  statusclass_io consumer's job").
- **`hash`** (`../hash`) backs the journal-era `classify` only: `content_hash(content:
  &str) -> String` is the hash it uses to compare a prompt and its generated files against
  what the map recorded. The store-era `classify_at_head` never calls it, hashing on-disk
  files through `store_hash::object_name` instead.
- **`schemas_map`** (`../schemas_map`) backs the journal-era `classify` only: `NaplMap` is
  the module map, with an ordered `prompts` map (keyed by module name, values
  `PromptRecord`) and an ordered `files` map (keyed by file path, values `FileRecord` whose
  `hash` field is the recorded content hash). A `PromptRecord` has an ordered `targets` map
  (keyed by target name, values `PromptTargetRecord`); a `PromptTargetRecord` has `files`
  (the generated file paths), `unattributed` (an optional flag), and `prompt_hash_at_gen`
  (the prompt hash recorded at generation). Look up keys and iterate these maps through
  their public API. `empty_map() -> NaplMap` builds an empty map (used by the journal-era
  test). The store-era `classify_at_head` never reads the map.

## The observed working state this module reads

The reducer cannot see the working tree, so a classification needs the caller's snapshot
of the module's on-disk hashes. The prompt side is cheap and computed here: the on-disk
prompt's store blob name is `store_hash::object_name(ObjectKind::Blob, prompt_bytes)`.
The generated-tree side is the on-disk generated tree's store tree name for one target,
which is produced by the working-tree observer seam described next; this module receives
it and never rebuilds a tree itself.

### The working-tree observer seam (a dependency, PIN-AT-GEN)

Computing the store tree name of a target's on-disk generated files is the working-tree
scan that the `snapshot_io` store variant owns (the seam map fixes the raw walk as
surviving there for working-tree scanning). This module does not reimplement that walk.
It receives the observer as a function reference, exactly the seam pattern the healing
and process shells already use for their injected capabilities:

    observe: &dyn Fn(&str) -> Result<Option<String>, String>

Given a target name it returns `Ok(Some(tree_name))` with the store tree name of that
target's current on-disk generated tree, `Ok(None)` when the target has no generated
files on disk, or `Err(message)` with a bare I/O error string. The CLI shell that wraps
this module builds this closure over the `snapshot_io` store-variant walk; the exact
signature of that walk is verified at gen time against the authored `snapshot_io`
variant (PIN-AT-GEN). This module forwards `observe`'s errors unchanged.

## `classify_at_head(provider, root, rel_path, module, targets, observe)`

`classify_at_head<P: store_reduce::ObjectProvider>(provider: &P, root: &std::path::Path,
rel_path: &str, module: &str, targets: &[String], observe: &dyn Fn(&str) ->
Result<Option<String>, String>) -> Result<StatusEntry, String>`. The store-era classifier,
carrying the transitional name (HALT-A1b). Classify one prompt
into a status entry. Every returned `StatusEntry` has `file` set to `rel_path`
verbatim. Map any `store_reduce::ReduceError` this function surfaces, whether returned
from a query or constructed here, into its `Display` string, rendered via the error's
`Display` implementation and never its `Debug` formatting, and return it as the `Err`.
Proceed in this exact order, which preserves the
pre-store classifier's cross-target precedence (drift before attribution before
prompt-staleness):

1. **Module presence.** Query `prompt_bytes_at_head(provider, module)`. When it is
   `None`, the module has no state at HEAD: return a `PromptStale` entry with detail
   exactly `never generated`. Hold the returned head prompt bytes for step 4.

2. **Per-target classification.** For each declared target, in the order `targets`
   gives them, build a `store_reduce::Observed` and call `store_reduce::classify`. The `Observed`'s
   `prompt_blob` is `Some(store_hash::object_name(ObjectKind::Blob, prompt_bytes))` over
   the on-disk prompt bytes read once at `root`, or `None` when the prompt file is
   absent; its `generated_tree` is the result of `observe(target)` (an `Err` is returned
   unchanged, a `None` stays `None`, a `Some(name)` is carried). Record each target's
   returned `store_reduce::Classification` alongside its target name, in order.

3. **Cross-target reporting precedence.** Scan the recorded classifications in target
   order and return at the first rule that fires:

   a. **Drift wins first, across every target.** For the first target whose
      classification is `Drifted`, detail the drift by reading the head tree: obtain the
      target's head generated tree with `tree_at(provider, module, target)`. The paths
      this tree names are **target-relative** tree paths (the tree is the target's own
      tree, so a path like `greeting/src/lib.rs` is relative to the target's generated
      directory, not to the workspace root). For each such target-relative path, in the
      tree's own order, form the **workspace-relative** path by joining it under the
      target's generated directory, `.napl/src/{target}/{tree_path}`, and read that
      workspace-relative path resolved against `root`. The first path that does not exist
      on disk yields a `Drift` entry with detail `{target}: {file_path} is missing`.
      Otherwise the first path whose on-disk store blob name
      (`store_hash::object_name(ObjectKind::Blob, file_bytes)`) differs from the hash the
      head tree records for it (the tree records the hash under the target-relative key)
      yields a `Drift` entry with detail `{target}: {file_path} was edited`. In both
      details `{file_path}` is the **workspace-relative** path
      `.napl/src/{target}/{tree_path}`, exactly the path the pre-store classifier rendered
      from the map's recorded workspace-relative file paths and the path the status
      goldens pin (for target `rust` and tree path `greeting/src/lib.rs` the detail reads
      `rust: .napl/src/rust/greeting/src/lib.rs was edited`), and `{target}` is the target
      name. The target-relative tree path is used only to index the head tree's recorded
      hash and to build the workspace-relative path; it is never rendered bare and never
      joined directly onto `root`. A file-read I/O failure while detailing returns the I/O
      error's display string.

   b. **Then unattributed, across every target.** For the first target whose
      classification is `Unattributed`, return an `Unattributed` entry whose detail is
      exactly `generated files lack prompt attribution — run napl gen {target} --force`,
      substituting the target name.

   c. **Then never-generated and prompt-staleness, per target in order.** For the first
      target whose classification is `NeverGenerated`, distinguish two cases: the module
      is present at HEAD (step 1 returned `Some`), so a `NeverGenerated` here is a target
      absent from the present module's state, and the entry is `PromptStale` with detail
      `{target}: not generated`. For the first target whose classification is
      `PromptStale`, return a `PromptStale` entry with detail `prompt changed since gen`.

   d. **Otherwise clean.** When no target fired a rule above, the module is clean at
      HEAD: return a `Clean` entry with an empty detail. A `Classification` of `Clean`,
      `CurrentStateOnly`, `Moved`, `Interrupted`, or `Reworded` reaches this clean
      result; a current-state-only module (the migrated emptied-mapl scar, whose head
      artifacts are present and match the working tree but whose recorded history was
      lost) is a non-error clean state, exactly following the reducer's no-recorded-history
      classification, and never an error status that would flip the command's exit code.

## `classify(root, rel_path, raw, module, targets, map)` (journal-era, preserved)

`classify(root: &std::path::Path, rel_path: &str, raw: &str, module: &str, targets:
&[String], map: &NaplMap) -> Result<StatusEntry, String>`: the journal-era classifier,
preserved exactly from the committed module for the currently generated `cmd_status_io`,
which calls it until its store switch gen. It reads the recorded module map, not the
store, and is neither a stub nor a delegation to `classify_at_head`. Classify one prompt.
Every returned `StatusEntry` has `file` set to `rel_path`. Compute the prompt hash as
`content_hash(raw)`. Look up the prompt's record in `map`'s `prompts` by `module`. Then,
in this exact order:

1. **If the record exists, check for drift first.** Walk the record's `targets` in order;
   for each target whose `unattributed` flag is not exactly `true`, walk its `files` in
   order. For each file path, resolve it against `root` (join). If that path does **not**
   exist on disk, the prompt has drifted: return a `Drift` entry with detail `{target}:
   {file_path} is missing`. Otherwise read the file to a string (propagating any I/O error
   as its display string), hash it with `content_hash`, and compare against the hash
   recorded for that file path in `map`'s `files` map. If they differ (including when the
   map has no record for that path), the prompt has drifted: return a `Drift` entry with
   detail `{target}: {file_path} was edited`. A target flagged `unattributed = true` is
   skipped in this drift check.
2. **If the record exists and did not drift, check attribution.** Walk the record's
   `targets` in order; if any target's `unattributed` flag is exactly `true`, return an
   `Unattributed` entry with detail `generated files lack prompt attribution — run napl
   gen {target} --force`.
3. **If the record does not exist**, the prompt was never generated: return a
   `PromptStale` entry with detail `never generated`.
4. **Otherwise check prompt-staleness against the declared targets.** Walk `targets` (the
   prompt's declared target list) in order. For a declared target with no entry in the
   record's `targets`, return a `PromptStale` entry with detail `{target}: not generated`.
   For a declared target whose record entry's `prompt_hash_at_gen` is not exactly the
   current prompt hash, return a `PromptStale` entry with detail `prompt changed since
   gen`.
5. **Otherwise the prompt is clean**: return a `Clean` entry with an empty detail.

This journal-era `classify` and its committed test are exactly the surface the retirement
marker's step 1 deletes once `cmd_status_io` has switched.

## The detail strings this module pins

The `detail` text this module writes is the observable contract the status scenarios
pin. Each string below is transcribed exactly, byte for byte, including the em dash the
unattributed detail carries verbatim from the pre-store classifier:

- the never-generated whole-prompt detail is exactly `never generated`;
- the target-absent detail is `{target}: not generated`;
- the drift missing detail is `{target}: {file_path} is missing`, where `{file_path}` is
  the workspace-relative path `.napl/src/{target}/{tree_path}`;
- the drift edited detail is `{target}: {file_path} was edited`, where `{file_path}` is
  the workspace-relative path `.napl/src/{target}/{tree_path}`;
- the unattributed detail is `generated files lack prompt attribution — run napl gen
  {target} --force`;
- the prompt-changed detail is `prompt changed since gen`;
- the clean detail is the empty string.

## Fixtures the tests pin

The unit corpus feeds an in-memory `store_reduce::ObjectProvider` built entirely from
the real upstream functions, exactly as the reducer's own corpus does: each fixture
serializes its objects through the upstream `store_objects`, `store_tree`, and
`store_hash` builders, indexes them by their real names, and answers `object_bytes` and
`head_snapshot_hash` from that index. No intermediate object name is transcribed. A
single prose module and target run through the corpus: module `greeting`, its prompt
file discovered at relative path `src/greeting.napl`, prompt bytes exactly `The greeting
module.\n`, target `rust`, and a one-file generated tree whose only entry is the
target-relative tree path `greeting/src/lib.rs`. That target-relative tree path
corresponds to the workspace-relative on-disk path `.napl/src/rust/greeting/src/lib.rs`,
which is where each fixture writes the generated file and which the drift detail renders.
Each fixture also supplies the `observe` closure and a temporary `root` holding the
on-disk files it needs at their workspace-relative locations, so the drift-detail reads
resolve.

- **SC_CLEAN**: HEAD carries `greeting` with a head module-state whose `promptBlob` is
  the blob of `The greeting module.\n`, whose one target `rust` names the one-file tree
  and a present attribution, and a `gen` head event. The on-disk prompt at `root` holds
  exactly `The greeting module.\n`, and the file at `.napl/src/rust/greeting/src/lib.rs`
  on disk holds bytes whose store blob name equals the head tree's recorded hash for the
  tree entry `greeting/src/lib.rs`, so nothing drifts. The
  `observe` closure returns `Ok(Some(head_tree_name))` for `rust`. `classify_at_head` returns a
  `Clean` entry with empty detail and `file` `src/greeting.napl`.
- **SC_ABSENT_MODULE**: HEAD does not carry `greeting` in its root.
  `prompt_bytes_at_head` returns `None`, so `classify_at_head` returns `PromptStale` with detail
  `never generated`, without consulting any target.
- **SC_ABSENT_TARGET**: like SC_CLEAN but the declared targets are `rust` and
  `typescript`, and the head module-state carries only `rust`. The `typescript` target
  classifies `NeverGenerated`, and because the module is present the entry is
  `PromptStale` with detail `typescript: not generated`. The `rust` target is clean, so
  the scan reports the target-absent case, not a drift or attribution case.
- **SC_PROMPT_STALE**: like SC_CLEAN but the on-disk prompt at `root` holds different
  bytes, so its store blob name differs from the head module-state's `promptBlob` and the
  `rust` target classifies `PromptStale`. `classify_at_head` returns `PromptStale` with detail
  `prompt changed since gen`.
- **SC_DRIFT_EDITED**: like SC_CLEAN but the file at `.napl/src/rust/greeting/src/lib.rs`
  on disk holds edited bytes whose store blob name differs from the head tree's recorded
  hash for the tree entry `greeting/src/lib.rs`, so `rust` classifies `Drifted`.
  `classify_at_head` returns `Drift` with detail `rust: .napl/src/rust/greeting/src/lib.rs was
  edited`, the workspace-relative path built from the target and the target-relative tree
  path. The `observe` closure returns the on-disk tree name (which differs from head),
  consistent with the reducer's `Drifted`.
- **SC_DRIFT_MISSING**: like SC_CLEAN but the file at
  `.napl/src/rust/greeting/src/lib.rs` is absent from disk, so `rust` classifies `Drifted`
  and the head-tree detail walk finds that workspace-relative path missing.
  `classify_at_head` returns `Drift` with detail `rust: .napl/src/rust/greeting/src/lib.rs is missing`.
- **SC_UNATTRIB**: like SC_CLEAN but the head module-state's `rust` target has no
  attribution, so `rust` classifies `Unattributed`. `classify_at_head` returns `Unattributed`
  with detail `generated files lack prompt attribution — run napl gen rust --force`.
- **SC_CURRENT_ONLY**: exactly the reducer's RS_CURRENT_ONLY shape, the migrated
  emptied-mapl scar: HEAD carries `greeting` with a head module-state identical in shape
  to SC_CLEAN's and, as its `eventHead`, the genesis sentinel (sixty-four `0`
  characters). The on-disk prompt and generated file match head. `rust` classifies
  `CurrentStateOnly`, and `classify_at_head` returns a `Clean` entry with empty detail.
- **SC_DRIFT_BEFORE_UNATTRIB**: declared targets `rust` and `typescript`, where `rust`
  classifies `Drifted` (its on-disk file was edited) and `typescript` classifies
  `Unattributed`. The cross-target scan reports the drift first: `classify_at_head` returns
  `Drift` with detail `rust: .napl/src/rust/greeting/src/lib.rs was edited`, proving drift
  on one target outranks unattributed on another.
- **SC_UNATTRIB_BEFORE_STALE**: declared targets `rust` and `typescript`, where `rust`
  classifies `Unattributed` and `typescript` classifies `PromptStale`. The scan reports
  the unattributed case first: `classify_at_head` returns `Unattributed` with detail `generated
  files lack prompt attribution — run napl gen rust --force`, proving unattributed
  outranks prompt-staleness across targets.

## Test and code discipline

The frontmatter test suite is a contract, not a sketch. Each case in it is realized by
its own dedicated test function that exercises only that case, so the number of
dedicated tests is at least the number of frontmatter cases. Never fold two or more
cases into one shared test, and a single test that loops over a table of inputs never
counts as the dedicated test any of those inputs requires: such a combined test may
exist only as an extra. Cases that differ only in their input while sharing a shape are
still distinct cases, each owed its own dedicated test.

Enumerate the case families, each owed its own dedicated verbatim test. The
never-generated cases: the module-absent case SC_ABSENT_MODULE asserting `PromptStale`
and detail `never generated`, and the target-absent case SC_ABSENT_TARGET asserting
`PromptStale` and detail `typescript: not generated`, two distinct tests that never
discharge one another because one pins the whole-prompt detail and the other the
per-target detail. The clean case SC_CLEAN asserting `Clean` and an empty detail. The
prompt-stale case SC_PROMPT_STALE asserting `PromptStale` and detail `prompt changed
since gen`, distinct from both never-generated cases. The drift cases: SC_DRIFT_EDITED
asserting `Drift` and detail `rust: .napl/src/rust/greeting/src/lib.rs was edited`, and
SC_DRIFT_MISSING asserting `Drift` and detail `rust: .napl/src/rust/greeting/src/lib.rs is
missing`, two distinct tests that never discharge one another because one pins the edited
detail and the other the missing detail, and each asserts the full workspace-relative CLI
path `.napl/src/rust/greeting/src/lib.rs`, never the bare target-relative tree path
`greeting/src/lib.rs`. The unattributed case SC_UNATTRIB asserting `Unattributed` and the
full
force detail. The current-state-only case SC_CURRENT_ONLY asserting `Clean` and an empty
detail, its own dedicated test, never weakened into a `PromptStale` or `Unattributed`
result and never treated as an error status. The cross-target precedence cases:
SC_DRIFT_BEFORE_UNATTRIB asserting `Drift` with the edited detail, and
SC_UNATTRIB_BEFORE_STALE asserting `Unattributed` with the force detail, each its own
test, proving the drift-then-attribution-then-staleness scan order. The file-field probe
case asserting the returned entry's `file` equals `src/greeting.napl`, its own test.

Inside a case's dedicated test, hand the code exactly the fixture that case names, and
assert its pinned expectation verbatim: the exact `FileStatus` variant and the exact
`detail` string, never a shorter or more convenient stand-in, never a re-derivation of a
value the case pins as a literal, and never a weakening of a pinned equality into an
`is_ok`, a membership, or a length-only check. The detail strings are asserted as their
full literals, including the em dash in the unattributed detail, which is transcribed
exactly as `generated files lack prompt attribution — run napl gen rust --force`, never
paraphrased and never de-punctuated.

The named-substitution prohibitions for this module's confusable outputs are strict.
Never assert `Clean` where a case pins `Drift`, `PromptStale`, or `Unattributed`, nor
the reverse. Never write the missing detail where a case pins the edited detail or the
reverse: `is missing` and `was edited` are distinct and each is transcribed as its case
names it. Never render the drift detail over the bare target-relative tree path: the
detail carries the workspace-relative path `.napl/src/{target}/{tree_path}`, and joining
the tree path directly onto `root` or rendering it without the `.napl/src/{target}/`
prefix is a defect that breaks the pinned status bytes. Never write `never generated`
where a case pins `{target}: not generated` or
the reverse. Never map `CurrentStateOnly` to an error status: the current-state-only case
pins `Clean`. Never substitute `store_hash::object_name` over a re-cased or re-encoded
payload for the exact on-disk file bytes, and never reuse the retired `content_hash`
scheme.

Closing mandate on one-to-one case fidelity. Every case in the frontmatter suite is
realized by exactly one dedicated test that hands the code that case's own fixture and
asserts that case's own pinned `status` and `detail`, neither narrower nor recomputed. A
test that inspects a different or narrower property than its case declares, that swaps in
a neighboring fixture, or that weakens a pinned equality, does not discharge the case.
Supplemental tests beyond the suite are named for what they add and never counted as any
suite case's dedicated test. The number of dedicated tests is at least the number of
frontmatter cases.

The journal-era `classify` keeps its own committed test, retained verbatim: classifying
any prompt whose `module` is not present in an `empty_map()` returns a `PromptStale` entry
whose `detail` is exactly `never generated` and whose `file` is the given `rel_path`. This
test drives the journal-era `classify` over the map, never `classify_at_head`, and is not
counted as, nor discharged by, any store fixture case.

Write no explanatory line or block comments in the generated code, and no doc comment on
any private item. The crate keeps its module-level `//!` summary. Every public type,
every public function, and every public struct field whose name alone does not convey its
contract carries a `///` doc comment restating its contract; simply named fields may carry
none. The private helper functions and private constants of this module carry no doc
comment. Beyond the module summary and these public-item doc comments the code carries no
commentary of any kind, and no doc comment contains a doctest code block. Use no em dashes
anywhere in the generated code except inside the one pinned unattributed detail string,
which carries its em dash verbatim as the pinned observable contract requires.

## RETIREMENT MARKER (post-C4, 3-gen alias dance)

This module is one arm of a same-identifier collision (HALT-A1b): the journal-era
`classify` and the store-era `classify_at_head` share the eventual canonical name
`classify`. The retirement slice runs three gens so the whole-workspace gate stays green
at every step:

1. This module: delete the journal-era `classify(root, rel_path, raw, module, targets,
   map)` and its `empty_map` never-generated test; rename `classify_at_head` to the
   canonical `classify`; keep `classify_at_head` as a thin forwarding function that calls
   the renamed `classify` so the not-yet-switched `cmd_status_io` still compiles. Drop the
   `hash` and `schemas_map` dependencies, now that nothing uses them.
2. `cmd_status_io`: switch its call site from `classify_at_head` back to `classify`.
3. This module: delete the `classify_at_head` forwarding alias.

After step 3 the store-era classifier holds the canonical name `classify` with the store
signature and no transitional name remains. Regen-all must not run while the dual API or
the transitional name is present in this prompt.
