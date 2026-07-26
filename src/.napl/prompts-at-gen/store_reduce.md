# Store reduce: the typed query layer over the content-addressed store

This module defines the derived-view reducer of the NAPL content-addressed store:
the typed, spine-walking query layer every store consumer reads through instead of
the retired journal. It is a rebuildable cache keyed by the current HEAD, never
authority and never a full scan. It never walks the whole object set; it follows
spines only, the snapshot parent chain and each module's linear event chain, and it
reads every object it touches through a single trusted gate that verifies the
object against its name before any field is believed.

It answers exactly the queries the design's binding consumer matrix names, and no
universal fold: a status and LSP classification, the head prompt bytes, a change
bundle since a baseline state, a file's tree-diff history, an event by its global
ordinal, the prompt diff of one event, a drift baseline, the head generated tree, the
resolved view of one arbitrary state for a target, a
module's move and reword events, and a materialized-where-available event graph.
Every query declares its behavior over migrated `legacy` events that carry the
`unknown` state sentinel: it returns an exact result, an explicitly partial result
marked as such in the payload, or a typed unsupported-for-legacy error, and it never
fabricates state to satisfy the modern shape.

Bring in `serde` and `serde_json`.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned
by the toolchain, leave it alone. Create this module as its own member crate in a
subdirectory named `store_reduce/`: `store_reduce/Cargo.toml` (package name
`store_reduce`) and `store_reduce/src/lib.rs`. Touch nothing outside
`store_reduce/`. Ensure `cargo test` passes from the workspace root before
finishing.

## Builds on five modules of this workspace

This crate composes on five generated sibling crates. Use each one's public API, do
not reimplement its types or logic, and do not depend on any hand-written crate.
Depend on exactly these five, and do not bring in the `sha2` crate directly.

- **`store_hash`** (`../store_hash`) supplies the object gate. It uses
  `store_hash::ObjectKind` with its variants `Blob`, `BlockIndex`, `Tree`,
  `ModuleState`, `Event`, and `Snapshot`; and `store_hash::verify_object(name:
  &str, bytes: &[u8]) -> Result<store_hash::VerifiedObject, store_hash::VerifyError>`
  which returns a `store_hash::VerifiedObject` with public fields `kind:
  store_hash::ObjectKind` and `payload: Vec<u8>`. This module never reimplements the
  envelope framing, the canonical JSON, or the SHA-256 naming; it verifies every
  object it reads through `verify_object` and trusts no bytes that fail.
- **`store_objects`** (`../store_objects`) supplies the provenance and state types.
  It uses `store_objects::Snapshot` (public fields `parents: Vec<String>`, `seq:
  u64`, `root: std::collections::BTreeMap<String, store_objects::RootEntry>`),
  `store_objects::RootEntry` (public fields `module_state: String`, `event_head:
  String`), `store_objects::ModuleState` (public fields `prompt_blob: String`,
  `block_index: String`, `mapl: Option<String>`, `ir: Option<String>`, `targets:
  std::collections::BTreeMap<String, store_objects::TargetArtifacts>`),
  `store_objects::TargetArtifacts` (public fields `generated_tree: String`,
  `attribution: Option<String>`), `store_objects::Event` (public fields `parents:
  Vec<String>`, `module: String`, `target: Option<String>`, `ordinal: u64`,
  `timestamp: String`, `engine: String`, `state_before: Option<store_objects::StateRef>`,
  `state_after: Option<store_objects::StateRef>`, `payload: store_objects::EventPayload`),
  the `store_objects::StateRef` enum with variants `State(String)` and `Unknown`, the
  `store_objects::EventPayload` enum with variants `Gen`, `Reword`, `Reconcile`,
  `Move`, `Derivation`, `Audit`, `Revert`, and `Legacy` carrying the matching field
  structs, the `store_objects::GenOutcome` enum with variants `Ok`, `Failed`, and
  `Interrupted`, and the `store_objects::DerivationOutcome` enum with variants `Ok`,
  `Retried`, `Failed`, and `Interrupted`; and the validators
  `store_objects::validate_snapshot(value: serde_json::Value) -> Result<store_objects::Snapshot,
  store_objects::StoreObjectError>`, `store_objects::validate_module_state(value:
  serde_json::Value) -> Result<store_objects::ModuleState, store_objects::StoreObjectError>`,
  and `store_objects::validate_event(value: serde_json::Value) -> Result<store_objects::Event,
  store_objects::StoreObjectError>`. This module resolves object names to these typed
  values through the validators and never reimplements their shapes or checks.
- **`store_blocks`** (`../store_blocks`) supplies the block-index type the prompt
  diff aligns. It uses `store_blocks::BlockIndex` and
  `store_blocks::validate_block_index(value: serde_json::Value) -> Result<store_blocks::BlockIndex,
  store_blocks::StoreBlockError>`. This module never re-segments a prompt; it loads
  the stored block-index object and validates it.
- **`store_tree`** (`../store_tree`) supplies the generated-tree type and diff. It
  uses `store_tree::Tree`, `store_tree::validate_tree(value: serde_json::Value) ->
  Result<store_tree::Tree, store_tree::StoreTreeError>`, `store_tree::TreeEntry` with
  its public fields (including `hash: String` and `kind: store_tree::EntryKind` whose
  variant `store_tree::EntryKind::Dir` names a subtree), and
  `store_tree::diff_trees(old_root: Option<&str>, new_root: Option<&str>, objects:
  &std::collections::BTreeMap<String, store_tree::Tree>) ->
  Result<Vec<store_tree::TreeChange>, store_tree::StoreTreeError>` with the
  `store_tree::TreeChange` enum (variants `Added { path, hash, mode }`, `Removed {
  path, hash, mode }`, `Modified { path, old_hash, old_mode, new_hash, new_mode }`).
  This module loads tree objects into the object map and calls `diff_trees`; it never
  reimplements tree diffing.
- **`store_diff`** (`../store_diff`) supplies the prompt alignment and the bundle. It
  uses `store_diff::ChangedBlock`, `store_diff::Attribution`,
  `store_diff::validate_attribution(value: serde_json::Value) -> Result<store_diff::Attribution,
  store_diff::StoreDiffError>`, `store_diff::Bundle`,
  `store_diff::diff_prompt(old_index: &store_blocks::BlockIndex, old_prompt: &str,
  new_index: &store_blocks::BlockIndex, new_prompt: &str) -> Vec<store_diff::ChangedBlock>`,
  `store_diff::build_bundle(module: &str, prompt_changes: &[store_diff::ChangedBlock],
  old_index: &store_blocks::BlockIndex, old_attribution: &store_diff::Attribution,
  new_index: &store_blocks::BlockIndex, new_attribution: &store_diff::Attribution,
  old_tree_root: Option<&str>, new_tree_root: Option<&str>, tree_objects:
  &std::collections::BTreeMap<String, store_tree::Tree>) -> Result<store_diff::Bundle,
  store_diff::StoreDiffError>`, and `store_diff::bundle_blob_name(bundle:
  &store_diff::Bundle) -> String`. The reducer is exactly the caller `store_diff`
  describes: it holds two module-states, resolves their `blockIndex`,
  `generatedTree`, and `attribution` hashes to concrete values, and then composes on
  `store_diff` for the prompt diff and the bundle; it never reimplements alignment,
  ownership, or bundle assembly.

## Content hashes are plain strings

Every content hash and every content-addressed object name is carried as a `String`,
matching the rest of the workspace, never a newtype. A well-formed hash is
sixty-four lowercase hexadecimal characters. This module does not itself re-validate
hash shape; the upstream validators and `store_hash::verify_object` already reject a
malformed name or a mismatched object, and the reducer only ever passes names it
read out of an already-verified parent object.

## The object provider

The store's read surface is a single synchronous trait, pinned by the store rewrite
plan before any Phase A prompt was authored so that no prompt invents its own
cross-crate contract. The plan fixes exactly two methods, conceptually
`objectBytes(hash) -> Option<bytes>` returning an object's full envelope bytes for
the caller to verify through `store_hash`, and `headSnapshotHash() -> Option<hash>`
returning the current HEAD snapshot's name. Expose that trait, and only that trait,
as the reducer's entire dependency on storage.

Expose a public trait `ObjectProvider` with exactly these two methods and no others:

- `fn object_bytes(&self, hash: &str) -> Option<Vec<u8>>`: the full envelope bytes of
  the object named `hash`, or `None` when the provider does not hold it. The bytes are
  unverified; the reducer verifies them.
- `fn head_snapshot_hash(&self) -> Option<String>`: the current HEAD snapshot's object
  name, or `None` when the store has no HEAD yet.

The reducer takes a `&P` where `P: ObjectProvider` on every query. It never mutates
the provider, never writes, and holds no other capability: no filesystem, no clock,
no randomness. A unit corpus feeds an in-memory provider; Phase B's `store_io`
implements the same trait over the on-disk store, and an integration test proves the
two providers answer identically over a fixture store. Because the reducer's only
inputs are this trait and the caller's arguments, it is deterministic and pure
relative to the provider's contents.

## The error type

Expose a public enum `ReduceError` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`)
with exactly these variants:

- `CorruptObject(String)`, carrying the offending object name, for any object the
  provider returned whose bytes fail `store_hash::verify_object`, whose verified kind
  is not the kind the reference demanded, or whose payload fails the matching upstream
  validator. A corrupt store is a loud, hard error: the reducer never silently skips a
  bad object and never degrades a corrupt read into an empty answer.
- `MissingObject(String)`, carrying the object name, for a name a query must resolve
  to answer that the provider does not hold. This is distinct from the graceful spine
  boundary below: a missing object that the current answer depends on is an error, not
  an empty result.
- `UnsupportedForLegacy`, for a query that cannot answer across an `unknown` state
  sentinel, namely a `bundle_since` whose baseline is the `unknown` state. The caller
  translates this to its own fallback, which for the gen consumer is full mode.

The error type does not model consumer error policy. Whether a consumer fails closed,
degrades to no diagnostics, or falls back to full mode is that consumer's decision in
a later phase; the reducer only reports the typed fact.

Implement `std::fmt::Display` for `ReduceError` so a consumer can render a reducer
failure as a bare, human-readable message that carries no `Debug` artifacts: no variant
name, no quotes, and no braces. `CorruptObject` renders `corrupt store object {name}`,
interpolating its carried object name verbatim. `MissingObject` renders `missing store
object {name}`, interpolating its carried object name verbatim. `UnsupportedForLegacy`
renders `query unsupported across a legacy state boundary`. This addition is purely
additive: the `Debug` derive is retained for the test assertions that pin variant
equality, and the reducer's own error construction and propagation are unchanged. The
`Display` impl and its `fmt` method carry no doc comment, matching the crate's existing
trait-impl style.

## The trusted read gate

Every object the reducer reads passes one private gate, so no downstream code ever
touches unverified bytes. Given a name and the `store_hash::ObjectKind` the reference
demands, the gate:

1. Fetches the bytes with `object_bytes`; `None` is `ReduceError::MissingObject` with
   that name.
2. Verifies the bytes with `store_hash::verify_object(name, &bytes)`; any
   `store_hash::VerifyError` is `ReduceError::CorruptObject` with that name.
3. Checks the verified kind equals the demanded kind; a mismatch is
   `ReduceError::CorruptObject` with that name. A `blob` referenced where a `tree`
   was expected, or any other cross-kind confusion, is corruption.
4. Returns the verified payload bytes for the caller to interpret.

For the JSON object kinds, a second private helper parses the verified payload bytes
into `serde_json::Value` and hands the value to the matching upstream validator
(`validate_snapshot`, `validate_module_state`, `validate_event`,
`validate_block_index`, `validate_tree`, or `validate_attribution`); a parse failure
or any validator error is `ReduceError::CorruptObject` with that name. A `blob`
payload is returned as raw bytes and never re-encoded. This gate is the module's only
deserialization of store bytes, and it is always strict: the reducer deserializes no
untrusted input into its own result types, so the deny-unknown-fields discipline the
store lane enforces at every nesting level is discharged upstream by these validators,
each of which already carries that discipline and its own rejection corpus, plus the
kind-and-hash gate here.

## Spine walking versus the genesis boundary

Two walks exist and they treat an absent object differently, deliberately:

- A **head-referent** read, an object named directly by the HEAD snapshot or by an
  object the current answer must materialize (the head snapshot itself, a module's
  head module-state, its block index, its prompt blob, its generated tree and
  subtrees, its attribution, its head event), is required: absence is
  `ReduceError::MissingObject`.
- A **spine ancestor** read, a parent snapshot or an ancestor event reached while
  walking backward through history, terminates the walk gracefully when absent: the
  provider legitimately retains a bounded window, so an absent ancestor is the genesis
  boundary of retained history, not corruption. The walk stops and the query answers
  from what it found, never erroring on a missing ancestor.

A walk follows the first parent of a snapshot and the first parent of an event; the
chains are linear for a single module because its conflict domain covers all its
targets, and the snapshot spine's first parent is the mainline history.

One head-referent read has a single, deliberate boundary value: a root entry's
`event_head`. The genesis sentinel is the all-zeros object name, sixty-four `0`
characters, the never-published boundary marker the migration writes as the
`event_head` of a current-state-only module (one whose current state survives on disk
but whose recorded history was lost, the emptied-mapl scar). A root entry whose
`event_head` is exactly that all-zeros sentinel denotes empty recorded history, not a
missing object: it is the module's genesis boundary, answered gracefully exactly as an
absent spine ancestor is, never `MissingObject`. This is a value refinement of the
head-referent rule, not a weakening of it: an `event_head` that is any other name yet
absent from the provider remains a loud `MissingObject`, so genuine corruption of a
real head event is still caught; only the one deliberate, never-published sentinel is
read as the empty-history boundary. Recognize it by that exact value before any load;
never fetch the sentinel from the provider. Every query that loads a root entry's head
event honors this boundary uniformly: the module's event chain over such a root is
empty, its classification is `CurrentStateOnly`, and an ordinal lookup skips the
historyless root.

## The classification query

Expose a public enum `Classification` (deriving `Debug`, `Clone`, `Copy`,
`PartialEq`, `Eq`, `serde::Serialize`, `serde::Deserialize`), serializing as a single
JSON string, each variant pinned to its exact wire token; a string outside the set is
a deserialization failure:

- `Classification::Clean` renders `clean`.
- `Classification::NeverGenerated` renders `never-generated`.
- `Classification::PromptStale` renders `prompt-stale`.
- `Classification::Drifted` renders `drifted`.
- `Classification::Unattributed` renders `unattributed`.
- `Classification::Reworded` renders `reworded`.
- `Classification::Interrupted` renders `interrupted`.
- `Classification::Moved` renders `moved`.
- `Classification::CurrentStateOnly` renders `current-state-only`. The module has
  current state at HEAD (a seeded module-state and a target) but no recorded
  generating event: its root entry's `event_head` is the genesis sentinel, the
  emptied-mapl scar carried through migration. This is distinct from
  `NeverGenerated`, which has no artifacts at all.

These are the reducer's own canonical tokens. The `drifted` token is deliberately not
the CLI render label `DRIFT`; mapping this rich classification down to the exact
today-CLI label is the `statusclass_io` consumer's job in a later phase, out of scope
here. The reducer produces the classification; the renderer maps it.

Because the reducer cannot see the working tree (it holds only the provider), it
receives the observed working state as an argument. Expose a public struct `Observed`
(deriving `Debug`, `Clone`, `PartialEq`, `Eq`, `serde::Serialize`,
`serde::Deserialize`, with `#[serde(deny_unknown_fields)]`), the caller's snapshot of
the module's current on-disk hashes. Public fields:

- `prompt_blob: Option<String>`, serde field name `promptBlob`, skipped from
  serialization when `None`. The hash of the module's current on-disk prompt bytes, or
  `None` when the prompt file is absent.
- `generated_tree: Option<String>`, serde field name `generatedTree`, skipped when
  `None`. The hash of the target's current on-disk generated tree, or `None` when it
  is absent.

Expose `classify<P: ObjectProvider>(provider: &P, module: &str, target: &str,
observed: &Observed) -> Result<Classification, ReduceError>`. It loads the HEAD
snapshot (head-referent; a missing or corrupt head is an error) and applies this
total, pinned precedence, returning at the first matching rule:

1. If HEAD is `None`, or `module` is absent from the head snapshot's root, or the
   module's head module-state has no entry for `target` in its `targets` map, return
   `Classification::NeverGenerated`. No generated artifacts exist for this target.
2. Otherwise, if the module's root entry `eventHead` is the genesis sentinel (the
   all-zeros never-published name, empty recorded history), return
   `Classification::CurrentStateOnly`. The module has current state and a target but no
   generating event, so there is no head event to read for the nature rules below and
   nothing a working comparison could restate; this is decided by the sentinel value
   without fetching any event object. This rule sits above the event-nature and
   working-comparison rules because a historyless HEAD has no event to classify.
3. Otherwise load the module's head event (the root entry's `eventHead`). If that
   event's payload is a `Gen` whose outcome is `Interrupted`, or a `Derivation` whose
   outcome is `Interrupted`, return `Classification::Interrupted`. An interrupted
   writer left the module mid-flight, and that qualifies the HEAD baseline before any
   working comparison.
4. Otherwise, if the head event's payload is a `Move`, return `Classification::Moved`.
5. Otherwise, if the head event's payload is a `Reword`, return
   `Classification::Reworded`.
6. Otherwise compare the observation to the head module-state. If
   `observed.prompt_blob` is not `Some(state.prompt_blob)` (absent, or a different
   hash), return `Classification::PromptStale`.
7. Otherwise, if `observed.generated_tree` is not `Some(target.generated_tree)`,
   return `Classification::Drifted`.
8. Otherwise, if the target's `attribution` is `None`, return
   `Classification::Unattributed`. The generated files exist and match but were never
   attributed.
9. Otherwise return `Classification::Clean`.

Rules three through five read the head event's recorded nature and take precedence over
the working comparison in rules six through eight, because a reworded, moved, or
interrupted HEAD changes what the baseline itself means. This precedence is observable
and pinned; do not reorder it. Classification is exact over legacy history: it depends
only on the HEAD state, which migration seeds fully, so a chain that contains legacy
events with `unknown` states still classifies exactly at the head.

## The head prompt bytes query

Expose `prompt_bytes_at_head<P: ObjectProvider>(provider: &P, module: &str) ->
Result<Option<Vec<u8>>, ReduceError>`. It loads the HEAD snapshot; if HEAD is `None`
or `module` is absent from its root, return `Ok(None)`. Otherwise load the module's
head module-state, then load its `prompt_blob` as a `Blob` object, and return
`Ok(Some(payload))` with the blob payload bytes exactly, never re-encoded. This
replaces the retired prompts-at-gen store and is byte-exact and exact over legacy,
because HEAD always names a concrete prompt blob.

## The bundle-since query

Expose a public enum `BundleMode` (deriving `Debug`, `Clone`, `Copy`, `PartialEq`,
`Eq`, `serde::Serialize`, `serde::Deserialize`), serializing as a single JSON string:

- `BundleMode::Full` renders `full`.
- `BundleMode::Diff` renders `diff`.

Expose a public struct `BundleQuery` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`,
`serde::Serialize`, `serde::Deserialize`, with `#[serde(deny_unknown_fields)]`), the
answer of a bundle-since query. Public fields:

- `mode: BundleMode`, serde field name `mode`. `Full` when there is no baseline to
  diff against, `Diff` when a bundle was assembled.
- `bundle: Option<store_diff::Bundle>`, serde field name `bundle`, skipped from
  serialization when `None`. Present exactly when `mode` is `Diff`, absent exactly when
  `mode` is `Full`.

Expose `bundle_since<P: ObjectProvider>(provider: &P, module: &str, target: &str,
baseline: Option<&store_objects::StateRef>) -> Result<BundleQuery, ReduceError>`. The
`baseline` is the state to diff HEAD against, taken as an `Option` so that the absence
of any baseline, a first-ever gen, is modeled directly:

- If `baseline` is `None`, there is no prior state: return `BundleQuery { mode:
  BundleMode::Full, bundle: None }`. The gen consumer reads this as full mode, as
  today.
- If `baseline` is `Some(store_objects::StateRef::Unknown)`, the baseline is a migrated
  `unknown` sentinel and no bundle can be computed across it: return
  `Err(ReduceError::UnsupportedForLegacy)`. The gen consumer falls back to full mode on
  this error.
- If `baseline` is `Some(store_objects::StateRef::State(old_name))`, assemble the diff.
  Load HEAD; if `module` is absent from the head root, the new side is a first gen and
  there is no head state to diff, so return `BundleQuery { mode: BundleMode::Full,
  bundle: None }`. Otherwise resolve both the old module-state (named `old_name`,
  head-referent: a named-but-absent baseline object is `MissingObject`) and the head
  module-state. From each state, for the given `target`, resolve to concrete values:
  the block index (load and validate the `block_index` object), the prompt string (load
  the `prompt_blob` blob and read its bytes as a UTF-8 string), the attribution (load
  the `attribution` blob when present and validate it through
  `store_diff::validate_attribution`, else an empty attribution for that module and
  target with no entries), and the generated tree root hash. Build the tree object map
  by loading, for both the old and the new generated tree root, that root tree and
  every subtree reachable through its `Dir` entries, inserting each under its own hash.
  Compute the prompt changes with `store_diff::diff_prompt(old_index, &old_prompt,
  new_index, &new_prompt)`, then call `store_diff::build_bundle` with the module, those
  prompt changes, the two indexes, the two attributions, the two generated tree roots as
  `Some`, and the assembled tree object map. Return `BundleQuery { mode:
  BundleMode::Diff, bundle: Some(bundle) }`. When the baseline state equals the head
  state, the prompt diff is empty and the trees are identical, so the assembled bundle
  is the empty no-op bundle, exactly what the audit consumer asserts for an
  expected-no-op.

## The file-history query

Expose a public struct `FileHistoryEntry` (deriving `Debug`, `Clone`, `PartialEq`,
`Eq`, `serde::Serialize`, `serde::Deserialize`, with `#[serde(deny_unknown_fields)]`),
one step at which a generated path changed. Public fields:

- `seq: u64`, serde field name `seq`. The sequence number of the snapshot at which the
  change was committed.
- `change: store_diff::ChangeKind`, serde field name `change`. Whether the path was
  added, removed, or modified at that step.
- `path: String`, serde field name `path`. The generated path, echoing the query's
  path.
- `old_hash: Option<String>`, serde field name `oldHash`, skipped when `None`. The
  path's hash before the change, present for a modified or removed step.
- `new_hash: Option<String>`, serde field name `newHash`, skipped when `None`. The
  path's hash after the change, present for a modified or added step.

Expose `file_history<P: ObjectProvider>(provider: &P, module: &str, target: &str, path:
&str) -> Result<Vec<FileHistoryEntry>, ReduceError>`. Trees are per module and per
target, so the query names the module and target whose generated tree carries the
path; the blame consumer already resolves a file to its owning module. Walk the
snapshot spine from HEAD backward through first parents. At each snapshot, resolve the
module's generated tree root for `target` (the module's module-state, then its target
artifacts) as the new side, and the same in that snapshot's first-parent snapshot as
the old side; a snapshot that lacks the module contributes a `None` root on its side.
Load each present root and its subtrees into the object map, call
`store_tree::diff_trees(old_root, new_root, objects)`, and for every returned
`TreeChange` whose `path` equals the queried `path`, push a `FileHistoryEntry` carrying
the child snapshot's `seq`, the projected `ChangeKind` and hashes (an `Added` change
sets `new_hash` only, a `Removed` change sets `old_hash` only, a `Modified` change sets
both), and the path. When the current snapshot's first parent is absent from the
provider, that parent contributes a `None` old root, so the diff of the current
snapshot against `None` still runs and a first appearance of the path surfaces as an
`Added` entry; the walk then stops at that genesis boundary. Otherwise continue to the
parent. Entries are ordered head-first, most recent first. Over legacy history
the tree-diff entries render exactly; where a legacy step referenced no materialized
tree, that step simply contributes no tree change and no entry.

## The event-by-ordinal query

Expose `event_by_ordinal<P: ObjectProvider>(provider: &P, ordinal: u64) ->
Result<Option<store_objects::Event>, ReduceError>`. The global ordinal equals the
sequence number of the snapshot that committed the event, so the lookup is a spine
walk, never a body scan of unrelated objects. If `ordinal` is zero return `Ok(None)`
(ordinals start at one). Load HEAD; if HEAD is `None` or `ordinal` exceeds the head
snapshot's `seq`, return `Ok(None)`. Otherwise walk the snapshot spine backward through
first parents until reaching the snapshot whose `seq` equals `ordinal`, stopping with
`Ok(None)` if the spine reaches the genesis boundary first. In that snapshot, load each
root entry's `event_head` event and return `Ok(Some(event))` for the one whose
`ordinal` equals the queried ordinal, the event that snapshot committed; if none
matches, return `Ok(None)`. A root entry whose `event_head` is the genesis sentinel
(empty recorded history) is skipped without a load: it committed no event, so it can
never match an ordinal and never raises `MissingObject`. A snapshot and its committed event are head-referent within
the located snapshot, so a corrupt or absent object there is an error, while a missing
ancestor snapshot on the way down is the genesis boundary.

## The prompt-diff-of-event query

Expose a public struct `PromptDiff` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`,
`serde::Serialize`, `serde::Deserialize`, with `#[serde(deny_unknown_fields)]`), the
prompt-side diff between one event's before and after states. Public fields:

- `legacy_partial: bool`, serde field name `legacyPartial`. `true` when the event's
  `state_before` or `state_after` is the `unknown` sentinel, so the diff could not be
  materialized and `changes` is empty; `false` when both sides were concrete or absent
  and the diff was computed.
- `changes: Vec<store_diff::ChangedBlock>`, serde field name `changes`. The prompt-side
  changes in emission order, empty when `legacy_partial` is `true`.

Expose `prompt_diff_of<P: ObjectProvider>(provider: &P, event: &store_objects::Event)
-> Result<PromptDiff, ReduceError>`. If either `state_before` or `state_after` is
`Some(store_objects::StateRef::Unknown)`, state materialization is unsupported across
the sentinel: return `PromptDiff { legacy_partial: true, changes: Vec::new() }`. This
is the partial legacy capability: the reducer never fabricates a materialized diff over
an `unknown` state. Otherwise resolve the old side (an absent `state_before` is treated
as an empty prior, so an added-from-nothing event diffs against an empty block index and
empty prompt) and the new side from their concrete state names: load and validate each
block index, and read each prompt blob's bytes as a string. Compute
`store_diff::diff_prompt(&old_index, &old_prompt, &new_index, &new_prompt)` and return
`PromptDiff { legacy_partial: false, changes }`. The event's module is not needed to
diff its prompt sides.

## The drift-baseline query

Expose a public struct `DriftBaseline` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`,
`serde::Serialize`, `serde::Deserialize`, with `#[serde(deny_unknown_fields)]`), the
exact head-anchored baseline the reconcile consumer diffs against. Public fields:

- `generated_tree: String`, serde field name `generatedTree`. The head generated tree
  root hash for the target.
- `tree: store_tree::Tree`, serde field name `tree`. The head generated tree object
  itself, resolved and validated.

Expose `drift_baseline<P: ObjectProvider>(provider: &P, module: &str, target: &str) ->
Result<DriftBaseline, ReduceError>`. Load HEAD; if `module` is absent from its root, or
the head module-state has no entry for `target`, return `ReduceError::MissingObject`
with the missing module-state name, because a drift check without a baseline is a loud
failure, not silent success. Otherwise resolve the target's `generated_tree` root, load
and validate that tree object, and return the root hash and the tree. This is exact and
head-anchored: no patch replay, the exact blobs to diff against.

## The tree-at query

Expose `tree_at<P: ObjectProvider>(provider: &P, module: &str, target: &str) ->
Result<Option<store_tree::Tree>, ReduceError>`. Load HEAD; if HEAD is `None`, or
`module` is absent from its root, or the head module-state has no entry for `target`,
return `Ok(None)`. Otherwise resolve the target's `generated_tree` root, load and
validate that tree object, and return `Ok(Some(tree))`. This is the head generated
tree, exact at head.

## The state-view query

This query is additive over the committed reducer and resolves one arbitrary state
name (an event's `state_before` or `state_after`) to the concrete per-event view its
consumers diff against. It is the public completion of the resolution `bundle_since`
performs internally: HALT 1 BLOCKER B observed that `store_reduce` exposed no public
"resolve a state name to its module-state and generated tree" query, so the blame
render store variant had to hand-walk module-states; `state_view` is that resolution,
so no consumer reimplements it. It resolves both consumer needs from one call: the
per-event prompt body two of these views diff, and the per-event generated tree two of
these views diff for a target through the committed `store_tree` walk.

Expose a public struct `StateView` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`,
`serde::Serialize`, `serde::Deserialize`, with `#[serde(deny_unknown_fields)]`), the
resolved view of one state for one target. Public fields:

- `legacy_partial: bool`, serde field name `legacyPartial`. `true` when the state is
  `Some(store_objects::StateRef::Unknown)`, the migrated `unknown` sentinel, so the
  state could not be materialized and every other field is empty or `None`; `false`
  when the state was concrete or absent and the view was resolved. This mirrors
  `prompt_diff_of`'s partial-legacy contract exactly: the reducer never fabricates a
  materialized view over an `unknown` state.
- `prompt_blob: Option<String>`, serde field name `promptBlob`, skipped from
  serialization when `None`. The resolved module-state's prompt blob object name; `None`
  when the state is absent (no prior) or `legacy_partial`.
- `prompt: String`, serde field name `prompt`. The resolved module-state's prompt body,
  read from its prompt blob's bytes as a UTF-8 string exactly as `bundle_since` and
  `prompt_diff_of` read a prompt blob; the empty string when the state is absent or
  `legacy_partial`. This is the exact prompt body a prompt-diff consumer diffs; it is
  never re-encoded and never a lossy round-trip.
- `generated_tree: Option<String>`, serde field name `generatedTree`, skipped when
  `None`. The requested `target`'s generated tree root object name in this state; `None`
  when the state is absent or `legacy_partial`, or when the resolved module-state has no
  entry for `target` in its `targets` map.
- `tree_objects: std::collections::BTreeMap<String, store_tree::Tree>`, serde field
  name `treeObjects`. The requested target's generated tree root and every subtree
  reachable through its `Dir` entries, each loaded, validated, and inserted under its
  own object name, exactly as `bundle_since` builds its tree object map for one root.
  Empty when `generated_tree` is `None`. A files-touched consumer merges the
  `tree_objects` of two `StateView`s and calls `store_tree::diff_trees(old_root,
  new_root, merged)` over them, so it never reimplements the tree walk.

Expose `state_view<P: ObjectProvider>(provider: &P, state: Option<&store_objects::StateRef>,
target: &str) -> Result<StateView, ReduceError>`, taking the state as an `Option` so an
absent `state_before` (an added-from-nothing event) is modeled directly:

- If `state` is `Some(store_objects::StateRef::Unknown)`, return `StateView {
  legacy_partial: true, prompt_blob: None, prompt: String::new(), generated_tree: None,
  tree_objects: empty }` without reading any object, exactly as `prompt_diff_of` and
  `bundle_since` short-circuit the `unknown` sentinel before any provider read.
- If `state` is `None`, there is no prior state to resolve: return `StateView {
  legacy_partial: false, prompt_blob: None, prompt: String::new(), generated_tree: None,
  tree_objects: empty }`, the empty prior an added-from-nothing side diffs against, the
  same empty prior `prompt_diff_of` uses for an absent `state_before`.
- If `state` is `Some(store_objects::StateRef::State(name))`, resolve it head-referent:
  load and validate the module-state named `name` (a named-but-absent state object is
  `ReduceError::MissingObject` with that name, and a corrupt one is
  `ReduceError::CorruptObject`, through the trusted gate, never a silent empty view).
  Set `prompt_blob` to `Some(state.prompt_blob)`; load that prompt blob as a `Blob`
  object and set `prompt` to its bytes read as a UTF-8 string. For the requested
  `target`, if the module-state's `targets` map has an entry, set `generated_tree` to
  `Some(that target's generated_tree root)` and build `tree_objects` by loading that
  root tree and every subtree reachable through its `Dir` entries under their own names;
  if the module-state has no entry for `target`, leave `generated_tree` `None` and
  `tree_objects` empty. Return the assembled `StateView` with `legacy_partial: false`.

This query is exact over concrete and absent states and explicitly partial over the
`unknown` sentinel, honoring the same legacy contract every other query declares. It
adds no new spine walk: it resolves one named state object head-referent, precisely the
resolution `bundle_since` already performs for its two states, now exposed as one query.

## The move-records and reword-chain queries

Expose `move_records<P: ObjectProvider>(provider: &P, module: &str) ->
Result<Vec<store_objects::Event>, ReduceError>` and `reword_chain<P: ObjectProvider>(provider:
&P, module: &str) -> Result<Vec<store_objects::Event>, ReduceError>`. Each walks the
module's linear event chain from its head event backward through first parents, and
collects, in head-first order, the events whose payload is a `Move` for `move_records`
or a `Reword` for `reword_chain`. Load HEAD; if HEAD is `None`, or `module` is absent
from its root, or the module's root entry `eventHead` is the genesis sentinel (empty
recorded history), return an empty vector. The head event is head-referent, but ancestor
events reached through the chain terminate the walk gracefully at the genesis boundary
when absent. A chain with no matching event yields an empty vector. Rewords are
post-migration only, so a legacy chain contributes no reword; `reword_chain` is exact
over post-migration events.

## The event-graph query

Expose a public struct `EventNode` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`,
`serde::Serialize`, `serde::Deserialize`, with `#[serde(deny_unknown_fields)]`), one
node of a module's event graph. Public fields:

- `event: store_objects::Event`, serde field name `event`. The event itself.
- `materialized: bool`, serde field name `materialized`. `true` when both the event's
  before and after states are concrete or absent and could be materialized, `false` for
  a legacy node whose `state_before` or `state_after` is the `unknown` sentinel.
- `state_before: Option<String>`, serde field name `stateBefore`, skipped when `None`.
  The concrete before-state name when known; `None` when the before state is absent or
  the `unknown` sentinel.
- `state_after: Option<String>`, serde field name `stateAfter`, skipped when `None`. The
  concrete after-state name when known; `None` when the after state is absent or the
  `unknown` sentinel.

Expose `event_graph<P: ObjectProvider>(provider: &P, module: &str) ->
Result<Vec<EventNode>, ReduceError>`. Load HEAD; if HEAD is `None`, or `module` is
absent from its root, or the module's root entry `eventHead` is the genesis sentinel
(empty recorded history), return an empty vector: a current-state-only module has no
event to graph. Otherwise walk the module's event chain from its head event
backward through first parents, in head-first order. For each event build an `EventNode`
whose `event` is the event; whose `state_before` and `state_after` are the concrete
state names when the corresponding `StateRef` is `State`, and `None` when it is `Unknown`
or absent; and whose `materialized` is `false` when either state is the `unknown`
sentinel and `true` otherwise. A legacy node carries its payload and classification (in
its own `event`) with materialized states unavailable, exactly the partial legacy
capability the site fixture builder and the wasm consumer read. The head event is
head-referent; ancestor events terminate the walk at the genesis boundary when absent.

## Fixtures the tests pin

The unit corpus feeds in-memory providers built entirely from the real upstream
functions, so no intermediate object name is transcribed: each fixture serializes its
objects through the upstream types and `store_hash`, indexes them by their real names,
and the provider answers `object_bytes` from that index and `head_snapshot_hash` from
the fixture's HEAD. A provider that answers over a fixed map of name to envelope bytes
plus one HEAD name is the standard in-memory `ObjectProvider` these tests use.

A single prose module and target run through the corpus: module `greeting`, target
`rust`, prompt bytes exactly `The greeting module.\n`, and a one-file generated tree
whose only entry is `greeting.rs`. Each fixture builds the objects it needs with the
upstream builders and validators, publishes their envelope bytes into the provider
index, and sets HEAD.

- **RS_CLEAN**: HEAD is a snapshot at `seq` 1 whose root maps `greeting` to a head
  module-state and a head event. The module-state's `promptBlob` is the blob of `The
  greeting module.\n`, its `blockIndex` is that prompt's validated block index, and its
  one target `rust` carries a `generatedTree` (the one-file tree) and a present
  `attribution`. The head event is a `gen` event at `ordinal` 1 with outcome `ok`, its
  `stateAfter` the head module-state name and `stateBefore` absent. The default
  `Observed` for this fixture, named `matching`, carries `promptBlob` equal to the head
  module-state's `promptBlob` and `generatedTree` equal to the target's `generatedTree`,
  so it matches head exactly. The `prompt_mismatch` observation keeps the matching
  `generatedTree` but sets `promptBlob` to a different well-formed hash; the
  `tree_mismatch` observation keeps the matching `promptBlob` but sets `generatedTree`
  to a different well-formed hash.
- **RS_UNATTRIB**: like RS_CLEAN but the target `rust` has no `attribution`, and the
  `matching` observation still matches the prompt and tree.
- **RS_REWORD**: like RS_CLEAN but the head event is a `reword` event, and its parent in
  the chain is the RS_CLEAN-style `gen` event; the observation matches head.
- **RS_INTERRUPTED**: like RS_CLEAN but the head event is a `gen` event with outcome
  `interrupted` whose `stateBefore` and `stateAfter` are equal per the non-advancing
  rule; the observation matches head.
- **RS_MOVED**: like RS_CLEAN but the head event is a `move` event whose parent is the
  `gen` event; the observation matches head.
- **RS_BUNDLE**: HEAD names a head module-state for `greeting` and `rust` identical to a
  baseline module-state also present in the provider, so a `bundle_since` whose baseline
  is that baseline state name diffs a state against its equal and assembles the empty
  no-op bundle. The head event references the baseline as `stateBefore` and the head
  state as `stateAfter`.
- **RS_DIFF**: HEAD names a head module-state whose `promptBlob` and `blockIndex` are a
  new prompt, and a head event whose `stateBefore` is a concrete baseline module-state
  with an older prompt and whose `stateAfter` is the head module-state, so
  `prompt_diff_of` over the head event returns a non-empty prompt-change list.
- **RS_HISTORY**: two snapshots. The parent snapshot at `seq` 1 maps `greeting` to a
  module-state whose `rust` target tree has `greeting.rs` at one blob hash; the head
  snapshot at `seq` 2, whose first parent is the `seq` 1 snapshot, maps `greeting` to a
  module-state whose `rust` target tree has `greeting.rs` at a different blob hash. The
  `seq` 1 snapshot's own first parent is absent from the provider, the genesis boundary.
- **RS_LEGACY**: HEAD is a snapshot whose root maps `greeting` to a concrete head
  module-state (migration seeds the head fully) and a head `gen` event with outcome `ok`
  whose first parent is a `legacy` event carrying `unknown` for both `stateBefore` and
  `stateAfter`. The observation matches head. The `legacy` event named by the tests is
  that parent legacy event.
- **RS_CLEAN_MISSING_STATE**: the RS_CLEAN provider with the head module-state object
  removed from the index, so resolving it is `MissingObject`. Its one mutation from
  RS_CLEAN is that absent module-state object; the observation it hands `classify` is the
  RS_CLEAN `matching` observation unchanged.
- **RS_CLEAN_CORRUPT_HEAD**: the RS_CLEAN provider whose HEAD name maps to bytes that do
  not hash to that name, so verifying the head snapshot is `CorruptObject`. Its one
  mutation from RS_CLEAN is those corrupted head bytes; the observation it hands
  `classify` is the RS_CLEAN `matching` observation unchanged.
- **RS_CLEAN_MISSING_EVENT**: the RS_CLEAN provider with the head event object removed
  from the index, so its head module-state resolves but resolving its head event is
  `MissingObject`. The head snapshot's `greeting` root entry still names that event by
  its real nonzero object name, which is not the genesis sentinel, so its `event_head`
  is a valid nonzero name absent from the provider rather than the all-zeros boundary.
  Its one mutation from RS_CLEAN is that absent event object; the observation it hands
  `classify` is the RS_CLEAN `matching` observation unchanged. This fixture drives every
  event-head query loud: `classify`, `event_graph`, and `event_by_ordinal` at ordinal
  one each raise `MissingObject`, the exact failing contrast to RS_CURRENT_ONLY's
  graceful genesis sentinel.
- **RS_CURRENT_ONLY**: a current-state-only store, exactly the shape migration writes for
  an emptied-mapl module. HEAD is a snapshot at `seq` 1 whose root maps `greeting` to a
  head module-state identical in shape to RS_CLEAN's (the same `promptBlob`, `blockIndex`,
  and one `rust` target with a `generatedTree` and a present `attribution`) and, as its
  `eventHead`, the genesis sentinel, the all-zeros object name of sixty-four `0`
  characters. The module-state object is published into the provider index, but no event
  object is: the sentinel is never published and is absent from the provider by
  construction. HEAD is the snapshot's name. The snapshot's own first parent is that same
  absent genesis sentinel. The `matching` observation is RS_CLEAN's, carrying the head
  module-state's `promptBlob` and the target's `generatedTree`, though `classify` returns
  before consulting it. This fixture drives every event-head query: `classify` returns
  `CurrentStateOnly`, `event_graph` (and through it the private module event-chain walk)
  returns an empty node list, and `event_by_ordinal` at ordinal 1 returns `Ok(None)` by
  skipping the historyless root. No object name in this fixture is transcribed; the
  genesis sentinel is the literal all-zeros string.

## Test and code discipline

The frontmatter test suite is a contract, not a sketch. Each case in it is realized by
its own dedicated test function that exercises only that case, so the number of
dedicated tests is at least the number of frontmatter cases. Never fold two or more
cases into one shared test, and a single test that loops over a table of inputs never
counts as the dedicated test any of those inputs requires: such a combined test may
exist only as an extra. Cases that differ only in their input while sharing a shape are
still distinct cases, each owed its own dedicated test. In particular, each of the nine
`Classification` wire-string cases gets its own dedicated test (`clean`,
`never-generated`, `prompt-stale`, `drifted`, `unattributed`, `reworded`,
`interrupted`, `moved`, `current-state-only`), and each of the `classify` behavior cases
gets its own
dedicated test even where several share a fixture: the clean, the module-absent
never-generated, the target-absent never-generated, prompt-stale, drifted, unattributed,
reworded, interrupted, and moved classify cases are nine separate tests, the
legacy-exact classify case is a tenth `classify` test distinct from the RS_CLEAN clean
case, and the current-state-only classify case over RS_CURRENT_ONLY is an eleventh,
asserting `Classification::CurrentStateOnly` and never weakened into `NeverGenerated`.
The current-state-only downstream cases each get their own dedicated test: the
`event_graph` over RS_CURRENT_ONLY asserting an empty node list (proving the private
module event-chain walk returns the empty chain at the genesis boundary rather than
raising `MissingObject`), and the `event_by_ordinal` at ordinal one over RS_CURRENT_ONLY
asserting `Ok(None)` (proving the historyless root is skipped, not loaded). Neither
discharges the other nor the classify case. The nonzero-absent-event-head cases over
RS_CLEAN_MISSING_EVENT are three separate dedicated tests, one each for `classify`,
`event_graph`, and `event_by_ordinal` at ordinal one, every one asserting
`ReduceError::MissingObject`. They pin that an `event_head` which is any nonzero name
absent from the provider stays a loud `MissingObject` across all three query paths, the
value-refinement's failing half that RS_CURRENT_ONLY's genesis sentinel never reaches;
none discharges another, and none is discharged by the RS_CLEAN_MISSING_STATE case,
whose absent object is the module-state rather than the event. The never-generated classify case whose condition is `module: absent` realizes it
as a module name the head snapshot's root does not contain, the same way the
`prompt_bytes_at_head` absent case does, and never as a target absent from a present
module's `targets` map; it hands `classify` the RS_CLEAN provider, that absent module
name, the target `rust`, and the RS_CLEAN `matching` observation, and asserts
`NeverGenerated`. The never-generated classify case whose condition is `target: absent`
is the distinct target-absent sub-branch: it hands `classify` the RS_CLEAN provider, the
real module `greeting`, a target name the RS_CLEAN head module-state's `targets` map does
not contain (RS_CLEAN carries only the target `rust`, so `typescript` is provably
absent), and the RS_CLEAN `matching` observation, and asserts `NeverGenerated`. This case
pins rule one's clause for a present module-state with no entry for the requested target,
exercising the branch the module-absent case cannot reach; the two never-generated
classify cases are distinct and neither discharges the other. Likewise every case that
expects a `ReduceError`
(`MissingObject`, `CorruptObject`, `UnsupportedForLegacy`) gets its own dedicated test,
every `is_none` case gets its own dedicated test, and every byte-pinned case gets its
own dedicated test.

Inside a case's dedicated test, hand the code exactly the fixture that case names, and
assert its pinned expectation verbatim: no shorter or more convenient stand-in, no
re-derivation of a value the case pins as a literal, and no weakening of a pinned
equality into an `is_ok`, an inequality-only, or a length-only check where the case
pins a value. The byte-pinned cases assert their exact literals. The
`prompt_bytes_at_head` case over RS_CLEAN asserts the returned bytes equal exactly `The
greeting module.\n`, the whole literal including its trailing newline, never a prefix
and never a recomputed hash of it. The no-op bundle case hands `bundle_since` the
RS_BUNDLE fixture and that fixture's present baseline state, which RS_BUNDLE builds equal
to head, and asserts `mode` `diff` and that `store_diff::bundle_blob_name` of the returned
bundle equals exactly
`6dc9ca1a0fe393bbed56cce83d42aadded789fac58c3f5ef22d2c13bf25d1bdc`, the verified empty
bundle blob name, obtained from `bundle_blob_name` and compared to the literal. The
full-mode case hands `bundle_since` the RS_BUNDLE fixture with baseline `None`, never
RS_CLEAN nor any lighter fixture in place of RS_BUNDLE, and asserts `mode` `full` and
that the `BundleQuery` value serializes through `store_hash::canonical_json` to exactly
`{"mode":"full"}` plus one trailing newline, obtained as the canonical JSON of the
serialized value and compared to the literal. Both `bundle_since` mode cases pin RS_BUNDLE
as their fixture and neither substitutes RS_CLEAN or any lighter fixture for it. Each `Classification` wire-string case
obtains the token by serializing the variant with `serde_json` and asserts it equals the
pinned quoted string exactly, `"clean"` for `Clean`, `"never-generated"` for
`NeverGenerated`, `"prompt-stale"` for `PromptStale`, `"drifted"` for `Drifted`,
`"unattributed"` for `Unattributed`, `"reworded"` for `Reworded`, `"interrupted"` for
`Interrupted`, and `"moved"` for `Moved`.

Where a case asserts a query result over a fixture, it builds that fixture's provider
from the real upstream functions and asserts the query's own pinned outcome. The
`event_by_ordinal` found case asserts the returned event's `ordinal` equals `1` and its
payload is the `gen` variant; the missing case asserts `event_by_ordinal` at ordinal `2`
is `None`, never conflating the two. The `file_history` change case asserts the returned
vector has length `2`, that its first entry's `change` is `Modified` and its `path` is
`greeting.rs`, in that head-first order; the empty case asserts `file_history` over
`missing.rs` is an empty vector, and neither discharges the other. The `move_records`
case asserts one collected event whose payload is the `Move` variant, and the
no-move case asserts an empty vector; the `reword_chain` case asserts one collected event
whose payload is the `Reword` variant, and the no-reword case asserts an empty vector;
`move_records` and `reword_chain` cases never discharge one another and the no-op cases
never substitute for the populated ones. The `event_graph` concrete case asserts one node
whose `materialized` is `true`; the legacy case asserts two nodes, the head node
`materialized` `true` and the legacy node `materialized` `false`, proving the partial
legacy capability, and it never collapses into the concrete case. The `prompt_diff_of`
concrete case asserts the returned `changes` equals `store_diff::diff_prompt` over the
same old and new indexes and prompts the fixture built, element for element in order, and
that `legacy_partial` is `false`; the legacy case asserts `legacy_partial` is `true` and
`changes` is empty, and neither discharges the other. The `drift_baseline` case asserts
the returned `generated_tree` equals the head target's generated tree root the fixture
built and that the returned `tree` equals that same validated tree value; the `tree_at`
present case asserts the returned tree's single entry name is `greeting.rs`, and the
absent case realizes its `module: absent` condition as a module name the head snapshot's
root does not contain, exactly as the never-generated classify case does and never as a
target absent from a present module, hands `tree_at` the RS_CLEAN provider and that absent
module name with target `rust`, and asserts `None`.

The five `state_view` cases are five separate dedicated tests, none discharging another.
The present-head case hands `state_view` the RS_CLEAN provider, the RS_CLEAN head event's
`state_after` (the head module-state name, obtained from the fixture's own head event or
root entry, never transcribed as a literal name), and target `rust`, and asserts
`legacy_partial` is `false`, that `prompt` equals exactly `The greeting module.\n` (the
whole literal including its trailing newline, never a prefix and never a recomputed hash),
that `generated_tree` equals the head target's generated tree root the fixture built, and
that the single `tree_objects` entry resolved at that root names `greeting.rs`. The
absent-state case hands `state_view` the RS_CLEAN provider, `None` for the state, and target
`rust`, and asserts `legacy_partial` `false`, `prompt` the empty string, `prompt_blob`
`None`, `generated_tree` `None`, and `tree_objects` empty. The unknown-state case hands
`state_view` the RS_CLEAN provider, `Some(store_objects::StateRef::Unknown)`, and target
`rust`, and asserts `legacy_partial` `true`, `prompt` empty, `prompt_blob` `None`,
`generated_tree` `None`, and `tree_objects` empty, proving the sentinel short-circuits
before any provider read exactly as the `prompt_diff_of` legacy case does. The
target-absent case hands `state_view` the RS_CLEAN provider, the head state, and target
`typescript` (which the RS_CLEAN head module-state's `targets` map does not contain), and
asserts `prompt` still equals `The greeting module.\n`, `prompt_blob` `Some`,
`generated_tree` `None`, and `tree_objects` empty, pinning the present-state-but-target-absent
branch distinct from the absent-state branch. The missing-state-object case hands
`state_view` the RS_CLEAN_MISSING_STATE provider, the head state name (now absent from the
index), and target `rust`, and asserts `ReduceError::MissingObject`, never a silent empty
view. The `prompt` value is asserted as its full literal, never re-derived; the
`legacy_partial` boolean is never swapped between the concrete and the unknown cases; and
the missing-state error is never weakened into an empty `StateView`.

The event-graph node round-trip case serializes one `EventNode`,
recovers it through `serde_json`, and asserts the recovered node equals the original
verbatim, never weakening that equality into an `is_ok` acceptance.

The legacy-capability trio is three distinct dedicated tests that must not be collapsed:
the exact case asserts `classify` over RS_LEGACY is `Clean`, proving a legacy event in the
chain does not taint an exact head classification; the partial case is the `event_graph`
legacy case asserting the legacy node's `materialized` is `false`; the unsupported case
hands `bundle_since` the RS_BUNDLE fixture with baseline
`Some(store_objects::StateRef::Unknown)`, never RS_LEGACY nor any other fixture in place
of RS_BUNDLE, and asserts `Err(ReduceError::UnsupportedForLegacy)`. The `unknown` sentinel
short-circuits before any provider read, yet the case still pins RS_BUNDLE and the test
hands it exactly that fixture with the `Unknown` baseline.
Each names the capability it proves and none stands in for another.

The error cases construct exactly the fixture each describes and assert the pinned error
variant. The missing-object case runs `classify` over RS_CLEAN_MISSING_STATE, whose sole
mutation from RS_CLEAN is that the head module-state object is absent from the provider,
and hands `classify` the RS_CLEAN `matching` observation, the same observation the clean
case uses, never a bespoke observation with mutated `promptBlob` or `generatedTree`
hashes; it asserts `ReduceError::MissingObject`. The corrupt-object case runs `classify`
over RS_CLEAN_CORRUPT_HEAD, whose sole mutation from RS_CLEAN is that the HEAD name maps to
bytes that do not verify, and likewise hands `classify` the RS_CLEAN `matching`
observation, never a bespoke observation with mutated hashes; it asserts
`ReduceError::CorruptObject`. The
unsupported-for-legacy case asserts `ReduceError::UnsupportedForLegacy` as above. The three
error variants are never interchanged: a test that pins `MissingObject` never accepts
`CorruptObject`, and neither ever accepts `UnsupportedForLegacy`.

The named-substitution prohibitions for this module's confusable tokens are strict. Never
write `clean` where a case pins `never-generated`, nor `drifted` where a case pins
`prompt-stale`, nor `unattributed` where a case pins `drifted`, nor `reworded` where a
case pins `moved`, nor `interrupted` where a case pins `reworded`, and never any other
substitution among the eight classification tokens; each is transcribed exactly as its
case names it. Never write `full` where a case pins `diff` or the reverse. Never confuse
`promptBlob` with `blockIndex`, `moduleState` with `eventHead`, `generatedTree` with
`attribution`, `stateBefore` with `stateAfter`, `ownedOld` with `ownedNew`, `oldHash` with
`newHash`, or `object_bytes` with `head_snapshot_hash`; each field, method, and serde name
is written exactly as this prompt names it. Never assert `materialized` `true` where a case
pins `false` or the reverse, and never swap the `MissingObject`, `CorruptObject`, and
`UnsupportedForLegacy` variants. The `prompt_mismatch` and `tree_mismatch` observations are
distinct: the prompt-stale case mutates only `promptBlob` and the drifted case mutates only
`generatedTree`, and neither reuses the other's mutation.

Closing mandate on one-to-one case fidelity. Every case in the frontmatter test suite
above, without exception, is realized by exactly one dedicated test that hands the code
that case's own fixture with its literal values copied verbatim from the case, and asserts
that case's own pinned expectation, neither narrower nor recomputed. A test that inspects a
different or narrower property than its case declares, that swaps in a lighter or
neighboring fixture, that weakens a pinned equality into an `is_ok`, inequality-only, or
length-only check where a value is pinned, or that reuses a sibling case's values, does not
discharge the case and leaves it untested. Two cases that share a shape but differ in a
fixture value or in the property asserted are two separate cases, each owed its own verbatim
test: the eight classification-token cases never discharge one another, the nine classify
behavior cases never discharge one another, the two never-generated classify cases (the
module-absent case and the target-absent case) never discharge one another, the two
`bundle_since` mode cases never discharge
the unsupported case, the two `file_history` cases never discharge one another, the two
`event_by_ordinal` cases never discharge one another, the two `prompt_diff_of` cases never
discharge one another, the two `tree_at` cases never discharge one another, the two
`move_records` cases never discharge one another, the two `reword_chain` cases never
discharge one another, the two `event_graph` cases never discharge one another, the five
`state_view` cases never discharge one another, and the
three legacy-capability cases never discharge one another. Supplemental tests beyond the
suite are named for what they add and are never counted as, nor substituted for, any suite
case's dedicated test. The number of dedicated tests is therefore at least the number of
frontmatter cases, and each case above is discharged by its own verbatim test.

Beyond the suite, one dedicated supplemental test per `ReduceError` variant asserts that
variant's exact `Display` line verbatim through `to_string()`: a `CorruptObject("abc")`
renders `corrupt store object abc`, a `MissingObject("abc")` renders `missing store
object abc`, and `UnsupportedForLegacy` renders `query unsupported across a legacy state
boundary`. Each of these three is its own dedicated test asserting only its own line, and
none replaces or subsumes a suite case.

Write no explanatory line or block comments in the generated code, and no doc comment on
any private item. The crate keeps its module-level `//!` summary. Every public type, every
public trait, every public trait method, every public enum variant, and every public
function carries a `///` doc comment restating its contract; a public struct field carries a
`///` doc comment only where its name alone does not convey the contract, and simply named
fields may carry none. The private helper functions and private constants of this module
carry no doc comment. Beyond the module summary and these public-item doc comments the code
carries no commentary of any kind, and no doc comment contains a doctest code block. Use no
em dashes anywhere in the generated code, including inside string literals and doc comments.
