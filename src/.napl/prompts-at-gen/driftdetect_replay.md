# Reconstructing a generated file's baseline from the content-addressed store

This module is the store-backed baseline-reconstruction core of the CLI's
generation-time drift detector. Given a read handle on the content-addressed store,
a module, a target, and one generated file's path, it resolves the exact content the
toolchain last wrote for that file: the blob the head generated tree names at that
path. During the store transition this module exposes two baseline APIs side by side. The
store-era `baseline_file_content` resolves the baseline the toolchain last wrote as the
exact head-tree blob; the journal-era `reconstruct_file_content`, preserved from the
pre-store detector, still rebuilds a file's baseline by replaying its recorded unified-diff
patches in gen order off the journal for consumers not yet switched to the store path. The
store keeps every generated tree as an exact, content-addressed Merkle object, so the
store-era baseline is not replayed at all but read directly, byte for byte, from the head
tree's blob. The store path performs no patch application and reads no journal: it walks the
head tree spine through the reducer and the object provider, verifying every object it
touches against its name, and returns the file's exact bytes. The preserved journal path is
the one that replays patches, and it retires in the delete-only retirement slice named at the
end of this document, leaving `baseline_file_content` as the single baseline API. It is pure relative to the provider's contents: no
filesystem of its own, no clock, no randomness. The I/O shell reads the current file
off disk and diffs it against the baseline this module returns; the shell owns the
provider, this module only reads through it. It depends only on generated sibling
crates, never on a hand-written crate.

Bring in `serde_json` for parsing verified subtree payload bytes into a value the
tree validator accepts.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned
by the toolchain, leave it alone. Create this module as its own member crate in a
subdirectory named `driftdetect_replay/`: `driftdetect_replay/Cargo.toml` (package
name `driftdetect_replay`) and `driftdetect_replay/src/lib.rs`. Touch nothing
outside `driftdetect_replay/`. Ensure `cargo test` passes from the workspace root
before finishing.

## Builds on sibling modules of this workspace

This crate composes on generated sibling crates. Use each one's public API, do not
reimplement its types or logic, and do not depend on any hand-written crate. Depend on
exactly the sibling crates named in this document, and do not bring in the `sha2` crate
directly. The first four crates below back the store-era `baseline_file_content`; the last
two, `schemas_journal` and `text_diff`, back only the journal-era `reconstruct_file_content`
preserved for the transition.

- **`store_reduce`** (`../store_reduce`) supplies the store read handle and the head
  generated-tree query. It uses `store_reduce::ObjectProvider`, the store's read
  trait, with exactly its two methods `object_bytes(&self, hash: &str) ->
  Option<Vec<u8>>` (the full unverified envelope bytes of an object, or `None` when
  the provider does not hold it) and `head_snapshot_hash(&self) -> Option<String>`;
  `store_reduce::tree_at<P: store_reduce::ObjectProvider>(provider: &P, module: &str,
  target: &str) -> Result<Option<store_tree::Tree>, store_reduce::ReduceError>`, which
  resolves and validates the target's head generated tree root, returning `Ok(None)`
  when HEAD is absent, when the module is absent from the head root, or when the head
  module-state has no entry for the target; and `store_reduce::ReduceError` with its
  variants, of which this module raises and reuses exactly `ReduceError::MissingObject(String)`
  (a head-referent object name the provider does not hold) and `ReduceError::CorruptObject(String)`
  (an object whose bytes fail verification, whose kind is wrong, or whose payload fails
  its validator). This module reads the head tree root only through `tree_at`; it never
  reimplements the snapshot walk, the module-state resolution, or the genesis-sentinel
  discipline that `tree_at` already owns.
- **`store_tree`** (`../store_tree`) supplies the tree object type and its validator.
  It uses `store_tree::Tree` with its public field `entries: Vec<store_tree::TreeEntry>`;
  `store_tree::TreeEntry` with its public fields `name: String`, `kind: store_tree::EntryKind`,
  `hash: String`, and `mode: u32`; `store_tree::EntryKind` with its variants
  `EntryKind::File` and `EntryKind::Dir`; and `store_tree::validate_tree(value:
  serde_json::Value) -> Result<store_tree::Tree, store_tree::StoreTreeError>`, which
  deserializes and validates a subtree object's payload. This module loads a subtree
  object and validates it through `validate_tree`; it never reimplements tree parsing,
  entry ordering, or the mode and name rules.
- **`store_hash`** (`../store_hash`) supplies the object gate. It uses
  `store_hash::ObjectKind` with its variants `ObjectKind::Tree` and `ObjectKind::Blob`;
  and `store_hash::verify_object(name: &str, bytes: &[u8]) ->
  Result<store_hash::VerifiedObject, store_hash::VerifyError>`, returning a
  `store_hash::VerifiedObject` with public fields `kind: store_hash::ObjectKind` and
  `payload: Vec<u8>`. This module verifies every subtree and every blob it reads through
  `verify_object` before believing a byte of it, and never reimplements the envelope
  framing, the canonical JSON, or the SHA-256 naming.
- **`store_objects`** (`../store_objects`) supplies the module-state and snapshot
  builders the test fixtures use to assemble a head store: `store_objects::ModuleState`
  and `store_objects::Snapshot`, published through `store_hash` and indexed by their
  real names so the in-memory provider answers over them. The production code of this
  module never constructs a `ModuleState` or a `Snapshot`: it reads the head generated
  tree only through `store_reduce::tree_at`, which owns the snapshot walk and the
  module-state resolution. This dependency exists so the fixtures build their head
  stores through the upstream types rather than hand-writing object bytes.
- **`schemas_journal`** (`../schemas_journal`) backs only the preserved journal-era
  `reconstruct_file_content`. It exposes the journal serde types: `JournalEntry`, a public
  struct with (among others) a public field `gen: i64` and a public field `files:
  Vec<JournalFile>`, where `JournalFile` has public fields `path: String` and `patch: String`.
  The journal-era entry takes journal entries as `&[schemas_journal::JournalEntry]`. The store
  path never reads a journal and never touches these types.
- **`text_diff`** (`../text_diff`) backs only the preserved journal-era
  `reconstruct_file_content`. It exposes `parse_hunks(patch: &str) -> Vec<Hunk>` and
  `apply_hunks(base: &str, hunks: &[Hunk]) -> String`, which parse a unified diff and apply it
  to a base text. The journal-era entry uses these to apply each recorded patch; the store path
  applies no patch and never touches these functions.

## Content hashes are plain strings

Every content-addressed object name this module handles is a `String`, matching the
rest of the workspace, never a newtype. A well-formed object name is sixty-four
lowercase hexadecimal characters. This module does not re-validate hash shape: the
upstream `tree_at` and `validate_tree` already reject a malformed name, and
`store_hash::verify_object` rejects a mismatched object, so this module only ever
passes names it read out of an already-verified parent tree object.

## The error type

This module reports the same typed facts the reducer does, and reuses
`store_reduce::ReduceError` rather than defining a parallel error enum, so a consumer
that already handles the reducer's errors handles this module's without translation.
It raises exactly two of that enum's variants:

- `store_reduce::ReduceError::MissingObject(name)`, carrying the object name, for a
  subtree or blob the walk must resolve to answer that the provider does not hold. A
  subtree or blob named by an already-resolved head tree is on the current authority
  path, so its absence is a loud error, not an empty answer: the head tree named it,
  and the store must hold it.
- `store_reduce::ReduceError::CorruptObject(name)`, carrying the object name, for a
  subtree or blob whose bytes fail `store_hash::verify_object`, whose verified kind is
  not the kind the reference demanded (a subtree entry names a `tree`, a file entry
  names a `blob`), whose subtree payload fails `store_tree::validate_tree`, or whose
  blob payload is not valid UTF-8. A corrupt store is a loud, hard failure: this module
  never silently skips a bad object and never degrades a corrupt read into an empty or
  a lossy answer.

An error `tree_at` itself returns (a missing or corrupt head snapshot, module-state,
or root generated tree) propagates unchanged, so the head-referent discipline `tree_at`
enforces at the top of the walk and this module's discipline over the subtrees and the
blob below it are one uniform contract.

## The trusted read gate

Every object this module reads below the head tree root passes one private gate, so no
downstream step ever touches unverified bytes. Given a name and the
`store_hash::ObjectKind` the reference demands, the gate:

1. Fetches the bytes with `provider.object_bytes(name)`; `None` is
   `ReduceError::MissingObject` with that name.
2. Verifies the bytes with `store_hash::verify_object(name, &bytes)`; any
   `store_hash::VerifyError` is `ReduceError::CorruptObject` with that name.
3. Checks the verified kind equals the demanded kind; a mismatch is
   `ReduceError::CorruptObject` with that name. A `blob` referenced where a `tree` was
   expected, or the reverse, is corruption.
4. Returns the verified payload bytes for the caller to interpret: a `tree` payload is
   parsed into a `serde_json::Value` and handed to `store_tree::validate_tree`, a parse
   failure or a validator error being `ReduceError::CorruptObject` with that name; a
   `blob` payload is returned as raw bytes and never re-encoded.

The head tree root itself is read through `store_reduce::tree_at`, which runs this same
discipline one level up, so the module never fetches or verifies the root by hand.

## Resolving a file's baseline content

Expose `baseline_file_content<P: store_reduce::ObjectProvider>(provider: &P, module:
&str, target: &str, path: &str) -> Result<Option<String>, store_reduce::ReduceError>`.
The `path` is the generated file's path as the head generated tree addresses it: a
slash-separated path relative to the target's generated-tree root, the same path space
`store_tree` reports and the reducer's file-history query names (for example
`greeting.rs` for a flat target file, or `src/lib.rs` for a nested one), never a path
resolved against the working-tree root. Translating a map-keyed generated path into
this tree-relative path is the I/O shell's job, not this module's.

Resolve the baseline by walking the head tree to the named leaf and reading its blob:

- Load the head generated tree root with `store_reduce::tree_at(provider, module,
  target)`. When it returns `Ok(None)`, there is no generated tree for this target (no
  HEAD, the module absent from the head root, or the target absent from the head
  module-state), so no baseline exists and the result is `Ok(None)`. When it returns
  an error, propagate that error unchanged. Otherwise take the root `store_tree::Tree`.
- Split `path` on the byte `/` into components. An empty path, or a path with an empty
  component, names no leaf, so the result is `Ok(None)`.
- Walk the components against the current tree level, starting at the root tree. For
  every component but the last, look for an entry of that level whose `name` equals the
  component and whose `kind` is `EntryKind::Dir`. When none matches (the component is
  absent, or names a file where a directory is needed), the path resolves to nothing
  and the result is `Ok(None)`. Otherwise load that directory entry's subtree through
  the read gate demanding `ObjectKind::Tree`, validate it into a `store_tree::Tree`, and
  descend into it as the new current level. A subtree the head tree names but the
  provider lacks is `ReduceError::MissingObject`, and a subtree that fails verification
  or validation is `ReduceError::CorruptObject`.
- For the last component, look for an entry of the current level whose `name` equals it
  and whose `kind` is `EntryKind::File`. When none matches (absent, or the name is a
  directory), the result is `Ok(None)`. Otherwise load that file entry's blob through
  the read gate demanding `ObjectKind::Blob`, interpret the verified payload bytes as a
  UTF-8 string, and return `Ok(Some(content))` with those exact bytes. A blob the head
  tree names but the provider lacks is `ReduceError::MissingObject`; a blob whose bytes
  fail verification, whose kind is not `Blob`, or whose payload is not valid UTF-8 is
  `ReduceError::CorruptObject`. The content is returned verbatim, never re-encoded and
  never lossily decoded.

So a flat one-file tree naming `greeting.rs` returns that file's exact head bytes, a
nested tree naming `src/lib.rs` returns the leaf reached through the `src` subtree, and
a path that no tree entry names returns `Ok(None)`, exactly as the preserved
journal-replay `reconstruct_file_content` returns `None` for a path no entry ever
touched. Unlike the replay,
the baseline is the exact stored blob, not a patch reconstruction, so there is no
accumulation, no ordering, and no partial-history gap: the head tree is the whole
truth of what the toolchain last wrote.

## The current-state-only module: the baseline is head-anchored, never event-anchored

A current-state-only module is one whose current state survives on disk but whose
recorded history was lost, the emptied-mapl scar migration carries through as a root
entry whose `event_head` is the genesis sentinel, the all-zeros never-published object
name. That sentinel is the boundary the reducer honors for every event and history
query: such a module's event chain is empty, its classification is
`CurrentStateOnly`, and an ordinal lookup skips its historyless root. Drift is not an
event or history query. The head-tree queries `tree_at` and `drift_baseline` never
read a root entry's `event_head` at all: they resolve the module-state and its target
`generatedTree` and stop, and migration seeds a current-state-only module's
module-state fully from its surviving working files, `generatedTree` included.
Therefore `baseline_file_content` over a current-state-only module resolves its
baseline from the head generated tree exactly as it does for a historied module,
returning the seeded head-tree content and never `None`. There is no separate rule and
no fallback for a historyless module: the baseline for drift is always the head tree,
whether or not any generating event backs it. The genesis sentinel changes what the
event queries answer, not what the file's baseline is. A module that genuinely has no
generated tree for the target is a different situation, `tree_at` returning `Ok(None)`
and the baseline being `Ok(None)`, and it is reached by the module or target being
absent, never by the event-head sentinel.

## The preserved journal-era baseline: `reconstruct_file_content(entries, file_path)`

During the store transition this crate also exposes the pre-store detector's journal-era
baseline reconstruction unchanged, so a consumer not yet switched to the store path keeps
resolving a lost file's baseline by replaying its journal patches. This entry reads no store
and touches no content-addressed object; it is the pre-store detector's pure core, retained
verbatim until its consumers switch and deleted at the retirement slice.

Expose `reconstruct_file_content(entries: &[schemas_journal::JournalEntry], file_path: &str)
-> Option<String>`: replay the patches recorded for `file_path` across the journal, oldest gen
first.

- Order the entries by ascending `gen` (do not assume they arrive sorted; sort a borrowed
  view, do not mutate the caller's slice).
- Start with no content yet (conceptually `None`).
- For each entry in gen order, look for a file in that entry's `files` whose `path` equals
  `file_path`. If found, take the current content so far (the empty string when there is none
  yet), apply that file's `patch` to it (parse the patch into hunks, then apply the hunks), and
  let the result become the new current content.
- After walking every entry, return the accumulated content, or `None` if no entry ever
  touched `file_path`.

So two entries whose patches first insert `line one` then append `line two` reconstruct to
exactly `line one\nline two`, while querying a path that no entry touches returns `None`. This
is the journal-replay baseline that `baseline_file_content` supersedes: the store baseline
reads the exact head-tree blob instead of accumulating patches, and the two agree on returning
nothing for a path no record ever named. This entry is pure relative to the journal entries it
is handed: no filesystem, no clock, no randomness, and no store read.

## Fixtures the tests pin

The unit corpus feeds in-memory providers built entirely from the real upstream
functions, so no intermediate object name is transcribed: each fixture serializes its
objects through the upstream types and `store_hash`, indexes them by their real names,
and the provider answers `object_bytes` from that index and `head_snapshot_hash` from
the fixture's HEAD. A provider that answers over a fixed map of name to envelope bytes
plus one HEAD name is the standard in-memory `store_reduce::ObjectProvider` these tests
use, the same shape the reducer's own corpus builds. A single prose module and target
run through the corpus: module `greeting`, target `rust`. The only byte-pinned literals
are the generated file contents each fixture chooses, `pub fn greet() {}` followed by
one newline for the flat file `greeting.rs`, and `pub fn lib() {}` followed by one
newline for the nested file `src/lib.rs`; every hash a fixture needs is computed by the
fixture from those bytes and the upstream builders, never written by hand.

Each fixture builds its head store the same way: publish the file blobs, build the
generated tree over them with `store_tree` and publish the tree and every subtree,
build a `store_objects::ModuleState` whose one `rust` target names that generated tree
root, publish it, build a `store_objects::Snapshot` at `seq` one whose one root entry
for `greeting` names that module-state and an `event_head`, publish it, and set HEAD to
the snapshot's name. Where a fixture needs a head event, it publishes a minimal `gen`
event with outcome `ok` and names it as the root entry's `event_head`; `tree_at` never
loads that event, so its exact shape is immaterial, but a real event keeps the snapshot
well formed.

- **RB_CLEAN**: a head store whose `greeting` module-state has one `rust` target whose
  generated tree is the flat one-file tree naming `greeting.rs` at the blob of `pub fn
  greet() {}` plus one newline. Its root entry's `event_head` is a published `gen` ok
  event. `baseline_file_content(provider, "greeting", "rust", "greeting.rs")` returns
  `Some("pub fn greet() {}\n")`; over the absent path `missing.rs` it returns `None`.
  The `module: absent` sub-case hands `baseline_file_content` a module name the head
  root does not contain and asserts `None`; the `target: absent` sub-case hands it the
  real module `greeting` with a target name the head module-state's `targets` map does
  not contain (RB_CLEAN carries only `rust`, so `typescript` is provably absent) and
  asserts `None`.
- **RB_NESTED**: like RB_CLEAN but the generated tree is the nested tree naming
  `src/lib.rs`, that is a root `src` directory entry whose subtree names `lib.rs` at the
  blob of `pub fn lib() {}` plus one newline. `baseline_file_content(provider,
  "greeting", "rust", "src/lib.rs")` returns `Some("pub fn lib() {}\n")`; over the path
  `greeting.rs/inner.rs`, whose first component names no directory entry (there is no
  `greeting.rs` at the root and it would be a file, not a directory, anyway), it returns
  `None`.
- **RB_NO_HEAD**: an empty store with no HEAD. `tree_at` returns `Ok(None)`, so
  `baseline_file_content(provider, "greeting", "rust", "greeting.rs")` returns `None`.
- **RB_CURRENT_ONLY**: a current-state-only head store, exactly the shape migration
  writes for an emptied-mapl module. Its `greeting` module-state is identical to
  RB_CLEAN's, one `rust` target naming the same flat `greeting.rs` generated tree over
  the same `pub fn greet() {}` plus one newline blob, but its root entry's `event_head`
  is the genesis sentinel, the all-zeros object name of sixty-four `0` characters, which
  is never published and is absent from the provider by construction. HEAD is the
  snapshot's name. `baseline_file_content(provider, "greeting", "rust", "greeting.rs")`
  returns `Some("pub fn greet() {}\n")`, byte-identical to RB_CLEAN's result, proving
  the baseline is read from the head tree independent of the event head, and never
  `None`. No object name in this fixture is transcribed; the genesis sentinel is the
  literal all-zeros string, recognized by `tree_at` upstream and never fetched here.
- **RB_MISSING_SUBTREE**: like RB_NESTED but the `src` directory entry's subtree object
  is omitted from the provider index while the root tree still names it.
  `baseline_file_content(provider, "greeting", "rust", "src/lib.rs")` resolves the root,
  finds the `src` directory entry, and fails loading its subtree as
  `ReduceError::MissingObject` naming that subtree's hash.
- **RB_MISSING_BLOB**: like RB_CLEAN but the `greeting.rs` file entry's blob object is
  omitted from the provider index while the tree still names it.
  `baseline_file_content(provider, "greeting", "rust", "greeting.rs")` resolves the tree,
  finds the file entry, and fails loading its blob as `ReduceError::MissingObject` naming
  that blob's hash.
- **RB_CORRUPT_BLOB**: like RB_CLEAN but the object filed at the `greeting.rs` file
  entry's blob name holds bytes that do not hash to that name (a different blob's
  envelope filed under the wrong name). `baseline_file_content(provider, "greeting",
  "rust", "greeting.rs")` resolves the tree, finds the file entry, reads its blob object,
  and fails verification as `ReduceError::CorruptObject` naming that blob's hash.

## Test and code discipline

The frontmatter test suite is a contract, not a sketch. Each case in it is realized by
its own dedicated test function that exercises only that case, so the number of
dedicated tests is at least the number of frontmatter cases. Never fold two or more
cases into one shared test, and a single test that loops over a table of inputs never
counts as the dedicated test any of those inputs requires: such a combined test may
exist only as an extra. Cases that differ only in their input while sharing a shape are
still distinct cases, each owed its own dedicated test.

Enumerate the case families by name, each owed its own dedicated verbatim test. The
content cases: the flat baseline over RB_CLEAN asserting `Some("pub fn greet() {}\n")`,
and the nested baseline over RB_NESTED asserting `Some("pub fn lib() {}\n")`, each its
own test asserting the whole literal string including its trailing newline, never a
prefix and never a recomputed hash of it. The nothing cases: the absent-path case over
RB_CLEAN (`missing.rs`), the not-a-directory-parent case over RB_NESTED
(`greeting.rs/inner.rs`), the module-absent case over RB_CLEAN, the target-absent case
over RB_CLEAN, and the no-head case over RB_NO_HEAD, each its own test asserting `None`,
and none discharging another: the module-absent and target-absent cases realize their
conditions distinctly, the module-absent case as a module name the head root does not
contain and the target-absent case as a target the present module-state's `targets` map
does not contain, exactly as the reducer's never-generated cases distinguish them. The
current-state-only case over RB_CURRENT_ONLY is its own dedicated test asserting
`Some("pub fn greet() {}\n")`, the same content the RB_CLEAN flat case asserts, proving
a genesis-sentinel event head does not change the baseline and never weakening the
result into `None`; it never collapses into the RB_CLEAN case and the RB_CLEAN case
never discharges it. The error cases: the missing-subtree case over RB_MISSING_SUBTREE
asserting `ReduceError::MissingObject`, the missing-blob case over RB_MISSING_BLOB
asserting `ReduceError::MissingObject`, and the corrupt-blob case over RB_CORRUPT_BLOB
asserting `ReduceError::CorruptObject`, each its own test.

The journal-era cases exercise the preserved `reconstruct_file_content` and are owed their
own dedicated tests, distinct from every store baseline case above: the patch-replay case,
building a journal whose two entries first insert `line one` then append `line two` and
asserting `reconstruct_file_content` returns `Some("line one\nline two")`, and the untouched-path
case, asserting `reconstruct_file_content` returns `None` for a path no journal entry names.
Each asserts its pinned outcome verbatim over `reconstruct_file_content`, never over
`baseline_file_content`, and neither discharges the other nor any store case.

Inside a case's dedicated test, build exactly the fixture that case names from the
upstream functions, hand `baseline_file_content` that case's exact module, target, and
path, and assert its pinned outcome verbatim: no shorter or more convenient stand-in, no
re-derivation of a value the case pins as a literal, and no weakening of a pinned
equality into an `is_ok`, an `is_some`, or a length-only check where the case pins a
value or a variant. The content cases assert the exact `Some(String)` literal; the
nothing cases assert exactly `None`; the error cases assert the exact `ReduceError`
variant and never a mere `is_err`. The two `MissingObject` cases (the missing subtree
and the missing blob) name distinct absent objects and neither discharges the other, and
neither is ever accepted where the corrupt-blob case pins `CorruptObject`: the
`MissingObject` and `CorruptObject` variants are never interchanged. The current-state-only
case and the RB_CLEAN flat case share their asserted content string but differ in their
fixture's event head, so they are two separate cases each owed its own verbatim test,
and the current-state-only case is the one that proves the event-head independence of
the baseline.

Closing mandate on one-to-one case fidelity. Every case in the frontmatter test suite
above, without exception, is realized by exactly one dedicated test that builds that
case's own fixture, hands the code that case's own module, target, and path, and asserts
that case's own pinned outcome, neither narrower nor recomputed. A test that inspects a
different or narrower property than its case declares, that swaps in a lighter or
neighboring fixture, that weakens a pinned equality into an `is_ok` or `is_some` check,
or that reuses a sibling case's values, does not discharge the case and leaves it
untested. Two cases that share a shape but differ in a fixture value or in the property
asserted are two separate cases, each owed its own verbatim test: the two content cases
never discharge one another, the five nothing cases never discharge one another, the
current-state-only case and the RB_CLEAN flat case never discharge one another, the
three error cases never discharge one another, and the two journal-era cases never
discharge one another nor any store case. Supplemental tests beyond the suite are
named for what they add and are never counted as, nor substituted for, any suite case's
dedicated test. The number of dedicated tests is therefore at least the number of
frontmatter cases, and each case above is discharged by its own verbatim test.

Write no explanatory line or block comments in the generated code, and no doc comment on
any private item. The crate keeps its module-level `//!` summary. Every public function
carries a `///` doc comment restating its contract. The private helper functions and
private constants of this module carry no doc comment. Beyond the module summary and
these public-item doc comments the code carries no commentary of any kind, and no doc
comment contains a doctest code block. Use no em dashes anywhere in the generated code,
including inside string literals and doc comments.

## Retirement of the journal-era baseline (post-C4 retirement slice, delete-only)

At the store-transition retirement slice, after the C4 activation and before regen-all, this
module drops its journal-era surface in one delete-only edit. Remove `reconstruct_file_content`;
remove its two journal-era frontmatter cases (the patch-replay case asserting
`Some("line one\nline two")` and the untouched-path case asserting `None`); remove the
`schemas_journal` and `text_diff` dependencies from the frontmatter `deps`; remove their two
`Builds on` bullets; remove the preserved-journal-era section and its dedicated-test paragraph;
and restore the intro to describe `baseline_file_content` as the module's single baseline API.
No store-era item is renamed and no signature changes: this is pure removal of the retired
surface, a delete-only slice with no coordinated consumer edit in this module. Regen-all must
not run while this journal-era surface is still present.
