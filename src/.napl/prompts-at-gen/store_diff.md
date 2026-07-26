# Store diff: hierarchical prompt alignment, attribution ownership, and the LLM bundle

This module defines the pure diff engine of the NAPL content-addressed store: the
structural comparison of two module-state prompt sides that produces the compact,
precise change bundle an agent, the reword judge, and the audit consumer read. It
does three things, all pure, no filesystem, no I/O, no clocks, no randomness:

- **Hierarchical prompt alignment**: given two block indexes and their prompt
  bytes, it aligns atoms first, then sub-spans inside a corresponding prose atom
  pair, and reports the changed occurrences at both levels with their old and new
  occurrence identity, byte-derived text, and line spans.
- **Attribution ownership resolution**: it maps occurrences to the line-based
  attribution document by span intersection, deliberately coarsening to the
  enclosing atom when a line range cannot uniquely select one sentence.
- **Bundle assembly**: it combines the prompt changes, the generated-tree diff,
  and the two ownership sides into one bundle that labels old ownership, new
  ownership, and unowned code changes distinctly, and renders that bundle to the
  canonical blob bytes the store references.

Bring in `serde` and `serde_json`.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and
owned by the toolchain, leave it alone. Create this module as its own member crate
in a subdirectory named `store_diff/`: `store_diff/Cargo.toml` (package name
`store_diff`) and `store_diff/src/lib.rs`. Touch nothing outside `store_diff/`.
Ensure `cargo test` passes from the workspace root before finishing.

## Builds on three modules of this workspace

This crate composes on three generated sibling crates. Use each one's public API,
do not reimplement its types or logic, and do not depend on any hand-written crate.
Depend on exactly these three, and do not bring in the `sha2` crate directly.

- **`store_blocks`** (`../store_blocks`) supplies the block-index types this
  module aligns. It uses `store_blocks::BlockIndex` with its public fields
  `seg_version: u32`, `atoms: Vec<store_blocks::AtomRecord>`, and `sub_spans:
  Vec<store_blocks::SubSpanRecord>`; `store_blocks::AtomRecord` with public fields
  `atom_index: u32`, `content_hash: String`, `byte_start: u32`, `byte_end: u32`,
  `line_start: u32`, `line_end: u32`; and `store_blocks::SubSpanRecord` with public
  fields `parent_atom_index: u32`, `sub_index: u32`, `content_hash: String`,
  `byte_start: u32`, `byte_end: u32`, `line_start: u32`, `line_end: u32`. This
  module treats every `content_hash` as an opaque occurrence token compared only
  for equality; it never recomputes a content hash and so does not depend on the
  `hash` crate.
- **`store_tree`** (`../store_tree`) supplies the generated-tree diff for the code
  side of the bundle. It uses `store_tree::Tree`,
  `store_tree::diff_trees(old_root: Option<&str>, new_root: Option<&str>, objects:
  &std::collections::BTreeMap<String, store_tree::Tree>) ->
  Result<Vec<store_tree::TreeChange>, store_tree::StoreTreeError>`, and the
  `store_tree::TreeChange` enum with its three variants `TreeChange::Added { path:
  String, hash: String, mode: u32 }`, `TreeChange::Removed { path: String, hash:
  String, mode: u32 }`, and `TreeChange::Modified { path: String, old_hash:
  String, old_mode: u32, new_hash: String, new_mode: u32 }`. This module calls
  `diff_trees` to obtain the code-side changes and never reimplements tree diffing.
- **`store_hash`** (`../store_hash`) supplies the blob framing for the rendered
  bundle. It uses `store_hash::ObjectKind` (the variant `ObjectKind::Blob`),
  `store_hash::canonical_json(value: &serde_json::Value) -> Vec<u8>`, and
  `store_hash::object_name(kind: store_hash::ObjectKind, payload: &[u8]) ->
  String`. The bundle is a `blob`: its bytes are the canonical JSON of the
  serialized bundle, and its name is the blob object name over those bytes. This
  module never reimplements canonical JSON or hashing.

This module does not depend on `store_objects`. It diffs already-resolved
`BlockIndex`, tree, and attribution values that a caller supplies, so it never
resolves an object name and never needs the module-state or event types. A caller
that holds two module-states resolves their `blockIndex`, `generatedTree`, and
`attribution` hashes to concrete values first, then calls this module.

## Content hashes are plain strings

Every content hash and every content-addressed name is carried as a `String`,
matching the rest of the workspace, never a newtype. A well-formed hash is
sixty-four lowercase hexadecimal characters (`0` through `9`, `a` through `f`).
The bundle validator rejects any hash-typed field of an occurrence side whose
string is not exactly that shape.

## The change kind and block level enums

Expose a public enum `ChangeKind` (deriving `Debug`, `Clone`, `Copy`,
`PartialEq`, `Eq`, `serde::Serialize`, `serde::Deserialize`), serializing as a
single JSON string, each variant pinned to its exact wire token; a string outside
the set is a deserialization failure:

- `ChangeKind::Added` renders `added`.
- `ChangeKind::Removed` renders `removed`.
- `ChangeKind::Modified` renders `modified`.

Expose a public enum `BlockLevel` (same derives), serializing as a single JSON
string, each variant pinned to its exact wire token:

- `BlockLevel::Atom` renders `atom`.
- `BlockLevel::SubSpan` renders `subSpan`.

## The occurrence side

Expose a public struct `OccurrenceSide` (deriving `Debug`, `Clone`, `PartialEq`,
`Eq`, `serde::Serialize`, `serde::Deserialize`, with
`#[serde(deny_unknown_fields)]`), one side of a changed block. Public fields:

- `atom_index: u32`, serde field name `atomIndex`. The atom the occurrence lives
  in: the atom's own index at atom level, or the enclosing atom's index at
  sub-span level.
- `sub_index: Option<u32>`, serde field name `subIndex`, skipped from
  serialization when `None`. Present only at sub-span level, the sub-span's index
  within its parent atom.
- `content_hash: String`, serde field name `contentHash`. The occurrence's content
  hash, copied from the block index verbatim.
- `text: String`, serde field name `text`. The occurrence's exact bytes, the
  prompt slice `[byteStart, byteEnd)` of the record, as a string.
- `line_start: u32`, serde field name `lineStart`, and `line_end: u32`, serde
  field name `lineEnd`. The occurrence's inclusive one-based line range.

Occurrence identity is snapshot-local: an atom occurrence is `(contentHash,
atomIndex)` and a sub-span occurrence is `(parentAtomIndex, subIndex,
contentHash)`. This module never uses index equality across versions to match
occurrences; it matches only on content hash.

## The changed block

Expose a public struct `ChangedBlock` (same derives, same
`#[serde(deny_unknown_fields)]`), one prompt-side change. Public fields:

- `change: ChangeKind`, serde field name `change`. Whether the block was added,
  removed, or modified.
- `level: BlockLevel`, serde field name `level`. Whether the block is an atom or a
  sub-span.
- `old: Option<OccurrenceSide>`, serde field name `old`, skipped when `None`. The
  old-version occurrence; `None` exactly for an added block.
- `new: Option<OccurrenceSide>`, serde field name `new`, skipped when `None`. The
  new-version occurrence; `None` exactly for a removed block.

The `change` label and the presence of the two sides are coupled: an `Added` block
has `old` `None` and `new` `Some`; a `Removed` block has `old` `Some` and `new`
`None`; a `Modified` block has both `Some`. The bundle validator enforces this
coupling.

## The owner reference and the ownership record

Expose a public struct `OwnerRef` (same derives, same
`#[serde(deny_unknown_fields)]`), the occurrence an ownership record attributes a
generated region to. Public fields:

- `level: BlockLevel`, serde field name `level`. Atom-level or sub-span-level
  ownership.
- `atom_index: u32`, serde field name `atomIndex`. The owning atom's index.
- `sub_index: Option<u32>`, serde field name `subIndex`, skipped when `None`.
  Present exactly at sub-span level.

The `level` and `sub_index` are coupled: an `Atom` owner has `sub_index` `None`, a
`SubSpan` owner has `sub_index` `Some`. The bundle validator enforces this.

Expose a public struct `OwnershipRecord` (same derives, same
`#[serde(deny_unknown_fields)]`), one attribution link resolved against a block
index. Public fields:

- `owner: OwnerRef`, serde field name `owner`. The occurrence that owns the region.
- `file: String`, serde field name `file`. The generated file path.
- `line_start: u32`, serde field name `lineStart`, and `line_end: u32`, serde
  field name `lineEnd`. The owned region's inclusive one-based generated-file line
  range, carried verbatim from the attribution entry's `lines`.
- `note: String`, serde field name `note`. The attribution entry's note.

## The code change

Expose a public struct `CodeChange` (same derives, same
`#[serde(deny_unknown_fields)]`), one generated-file change projected from a
`store_tree::TreeChange`. Public fields:

- `change: ChangeKind`, serde field name `change`.
- `path: String`, serde field name `path`. The full slash-joined leaf path.
- `hash: Option<String>`, serde field name `hash`, skipped when `None`. Present for
  an added or removed change.
- `mode: Option<u32>`, serde field name `mode`, skipped when `None`. Present for an
  added or removed change.
- `old_hash: Option<String>`, serde field name `oldHash`, skipped when `None`.
- `old_mode: Option<u32>`, serde field name `oldMode`, skipped when `None`.
- `new_hash: Option<String>`, serde field name `newHash`, skipped when `None`.
- `new_mode: Option<u32>`, serde field name `newMode`, skipped when `None`.

An `Added` code change carries `hash` and `mode` and none of the old or new pair;
a `Removed` code change carries `hash` and `mode`; a `Modified` code change carries
`oldHash`, `oldMode`, `newHash`, `newMode` and no bare `hash` or `mode`. Expose
`code_change_from_tree(change: &store_tree::TreeChange) -> CodeChange` that
projects a `TreeChange` into this shape: `Added` to `change` `Added` with `hash`
and `mode`, `Removed` to `change` `Removed` with `hash` and `mode`, and `Modified`
to `change` `Modified` with the four old and new fields.

## The attribution input types

The attribution document is authored line-based, keyed to prompt line ranges, and
this module consumes it as already-parsed values. Expose a public struct
`OwnershipEntry` (same derives, same `#[serde(deny_unknown_fields)]`), one
attribution entry, matching the on-disk shape exactly. Public fields:

- `prompt_lines: [u32; 2]`, serde field name `promptLines`. The inclusive one-based
  prompt line range this entry attributes, a two-element array `[start, end]`.
- `file: String`, serde field name `file`. The generated file.
- `lines: [u32; 2]`, serde field name `lines`. The inclusive one-based generated
  file line range, a two-element array `[start, end]`.
- `note: String`, serde field name `note`. The human note.

Expose a public struct `Attribution` (same derives, same
`#[serde(deny_unknown_fields)]`), one target's attribution document. Public fields:

- `module: String`, serde field name `module`.
- `target: String`, serde field name `target`.
- `entries: Vec<OwnershipEntry>`, serde field name `entries`.

Expose `validate_attribution(value: serde_json::Value) -> Result<Attribution,
StoreDiffError>`: deserialize the JSON value into an `Attribution`, returning
`StoreDiffError::Malformed` on any deserialization failure, then check that every
entry's `promptLines` and `lines` are ascending, that is element 0 is less than or
equal to element 1, else `StoreDiffError::InvalidLineRange`.

## The bundle

Expose a public struct `Bundle` (same derives, same
`#[serde(deny_unknown_fields)]`), the assembled diff bundle for one module. Public
fields, in this shape:

- `module: String`, serde field name `module`.
- `prompt_changes: Vec<ChangedBlock>`, serde field name `promptChanges`. The
  prompt-side changes in emission order.
- `owned_old: Vec<OwnershipRecord>`, serde field name `ownedOld`. Generated regions
  a changed block owned on the old side and whose file actually changed.
- `owned_new: Vec<OwnershipRecord>`, serde field name `ownedNew`. The same on the
  new side.
- `unowned: Vec<CodeChange>`, serde field name `unowned`. Code changes owned by no
  changed prompt block, the audit signal that code moved with no prompt cause.

## The error type

Expose a public enum `StoreDiffError` (deriving `Debug`, `Clone`, `PartialEq`,
`Eq`) with exactly these variants:

- `Malformed(String)`, carrying serde's message, for any deserialization failure
  (an unknown field at any nesting level, a missing required field, a wrong JSON
  type, an integer outside `u32`).
- `MalformedHash`, an occurrence-side `contentHash` that is not sixty-four
  lowercase hex.
- `InconsistentChange`, a changed block whose `change` label disagrees with the
  presence of its `old` and `new` sides.
- `InconsistentOwner`, an owner whose `level` disagrees with the presence of its
  `sub_index`.
- `InvalidLineRange`, an occurrence side, attribution `promptLines`, or attribution
  `lines` whose start exceeds its end.
- `MissingObject`, a tree root or subtree the bundle's tree diff needed but the
  supplied object map did not contain (surfaced from `store_tree`).

## Validating a bundle

Expose `validate_bundle(value: serde_json::Value) -> Result<Bundle,
StoreDiffError>`: deserialize the JSON value into a `Bundle`, returning
`StoreDiffError::Malformed` on any deserialization failure, then apply these
semantic checks, returning the first failure:

- For each changed block: every present occurrence side's `contentHash` is a
  well-formed hash, else `StoreDiffError::MalformedHash`; every present occurrence
  side has `lineStart` less than or equal to `lineEnd`, else
  `StoreDiffError::InvalidLineRange`; the `change` label matches the two sides
  (`Added` needs `old` absent and `new` present, `Removed` needs `old` present and
  `new` absent, `Modified` needs both present), else
  `StoreDiffError::InconsistentChange`.
- For each ownership record in `ownedOld` and `ownedNew`, and for every `owner` on
  a bundle: an `Atom` owner has no `subIndex` and a `SubSpan` owner has a
  `subIndex`, else `StoreDiffError::InconsistentOwner`.

## The two-stage alignment

Both the atom level and the sub-span level align two sequences of content-hash
tokens by the same deterministic two-stage rule. Stage one finds the identical
anchors by a longest-common-subsequence over the token sequences. Stage two pairs
the runs of non-anchor tokens between consecutive anchors positionally, so a
changed token keeps its correspondence and duplicate ties break toward the nearest
index.

The longest-common-subsequence is computed by the standard dynamic-programming
length table over token equality, and the anchors are recovered by a forward
traceback that is fully deterministic: walking from the start of both sequences,
at each step take a diagonal match when the two current tokens are equal, else
advance the old cursor when the table value below is greater than or equal to the
table value to the right, else advance the new cursor. This traceback rule is the
pinned tie-break; do not substitute a different one.

Given the anchors, emit the alignment operations in this canonical order. Treat the
end of both sequences as a final sentinel anchor. For each anchor in turn, first
resolve the gap of non-anchor tokens that precedes it: pair the old-run and new-run
positionally, emitting a `Modified` operation `(oldIndex, newIndex)` for each of
the first `min(oldRunLen, newRunLen)` pairs in order, then a `Removed` operation
for each leftover old-run index in order, then an `Added` operation for each
leftover new-run index in order; then emit the anchor itself as an `Unchanged`
operation. The final sentinel contributes its preceding gap but no anchor
operation. This order is observable and pinned.

## Hierarchical prompt diff

Expose `diff_prompt(old_index: &store_blocks::BlockIndex, old_prompt: &str,
new_index: &store_blocks::BlockIndex, new_prompt: &str) -> Vec<ChangedBlock>`. It
is total: each `content_hash` is treated as an opaque token, each `text` is the
prompt slice of the record's byte range, and the caller supplies prompt bytes
consistent with the index (the same precondition `store_blocks::reconstruct`
carries).

Run the two-stage alignment over the atoms' `content_hash` sequences and walk the
operations in emission order:

- An `Unchanged` atom operation emits nothing: the atoms are byte-identical.
- An `Added` atom operation emits one `ChangedBlock` with `change` `Added`, `level`
  `Atom`, `old` `None`, and `new` an `OccurrenceSide` for the new atom (its
  `atomIndex`, no `subIndex`, its `contentHash`, its prompt slice as `text`, and
  its line range). An added atom's own sub-spans are never cross-matched into any
  other atom; the whole atom is one added block.
- A `Removed` atom operation emits one `ChangedBlock` with `change` `Removed`,
  `level` `Atom`, `old` the removed atom's `OccurrenceSide`, and `new` `None`.
- A `Modified` atom operation names a corresponding atom pair. An atom is
  **sub-span-reliable** when it carries at least two sub-spans in the index; an
  atom with zero or one sub-span (a frontmatter, heading, fenced-block, whitespace,
  protected, or otherwise unsplittable atom) is not reliable. When **both** atoms
  of the pair are sub-span-reliable, diff at the sub-span level (below). Otherwise
  the pair degrades to an atom-level block: emit one `ChangedBlock` with `change`
  `Modified`, `level` `Atom`, `old` the old atom's `OccurrenceSide`, and `new` the
  new atom's `OccurrenceSide`.

The sub-span level runs the same two-stage alignment over the two atoms' sub-span
`content_hash` sequences, taken in `subIndex` order, and walks the operations in
emission order. Sub-span matching stays strictly within this atom pair; a sub-span
is never matched into another atom's sub-spans. Each operation emits a
`ChangedBlock` with `level` `SubSpan`:

- `Unchanged` emits nothing.
- `Added` emits `change` `Added`, `old` `None`, `new` the new sub-span's
  `OccurrenceSide` (its parent atom's index as `atomIndex`, its `subIndex`, its
  `contentHash`, its prompt slice as `text`, its line range).
- `Removed` emits `change` `Removed`, `old` the old sub-span's `OccurrenceSide`,
  `new` `None`.
- `Modified` emits `change` `Modified`, `old` and `new` the two sub-spans'
  occurrence sides.

Because an insertion adds an atom while the following identical atoms remain
anchors, an insertion near the top adds exactly one atom block and never churns the
suffix. Because a paragraph that splits differently between versions leaves one
side without reliable sub-spans, that atom pair degrades to a single atom-level
block rather than a churn of cross-matched sentences.

## Attribution ownership resolution

Expose `resolve_ownership(index: &store_blocks::BlockIndex, attribution:
&Attribution) -> Vec<OwnershipRecord>`. For each attribution entry in order,
intersect its `promptLines` range against the index by inclusive line overlap (two
inclusive ranges `[a0, a1]` and `[b0, b1]` overlap when `a0 <= b1` and `b0 <= a1`)
and resolve one owner, coarsening deliberately when a line cannot uniquely select a
sentence:

- Collect the sub-spans whose line range overlaps the entry's `promptLines`.
- If exactly one sub-span overlaps, the owner is that sub-span: a `SubSpan`
  `OwnerRef` with its parent atom's index and its `subIndex`.
- If two or more sub-spans overlap and they all share one parent atom, ownership
  **coarsens to the enclosing atom**: an `Atom` `OwnerRef` with that atom's index.
  A line range that intersects several sibling sentences deliberately owns at the
  atom level rather than guessing a sentence split; this is the two-sentences-on-
  one-line rule.
- If the overlapping sub-spans span more than one atom, emit one `Atom`-owner
  record per overlapped atom in ascending atom-index order, all carrying the
  entry's file, lines, and note.
- If no sub-span overlaps, fall back to atoms: collect the atoms whose line range
  overlaps `promptLines`; a single overlapped atom yields one `Atom`-owner record,
  several yield one `Atom`-owner record per atom in ascending index order, and no
  overlap at all yields no record for this entry (the entry references lines
  outside this index version and is dropped).

Each emitted `OwnershipRecord` carries the resolved `owner`, the entry's `file`,
its `lines[0]` as `lineStart` and `lines[1]` as `lineEnd`, and its `note`.

## Bundle assembly

Expose `build_bundle(module: &str, prompt_changes: &[ChangedBlock], old_index:
&store_blocks::BlockIndex, old_attribution: &Attribution, new_index:
&store_blocks::BlockIndex, new_attribution: &Attribution, old_tree_root:
Option<&str>, new_tree_root: Option<&str>, tree_objects:
&std::collections::BTreeMap<String, store_tree::Tree>) -> Result<Bundle,
StoreDiffError>`. It assembles the bundle:

- Compute the code-side changes by calling `store_tree::diff_trees(old_tree_root,
  new_tree_root, tree_objects)`; on `store_tree::StoreTreeError::MissingObject`
  return `StoreDiffError::MissingObject`, and on any other `store_tree` error
  return `StoreDiffError::MissingObject` as well since a well-formed caller only
  reaches the missing-object path here. Project each returned `TreeChange` into a
  `CodeChange` through `code_change_from_tree`.
- Let the changed-file set be the `path` of every code change. An `OwnerRef`
  **matches** a changed-block occurrence side when they name the same `atomIndex`
  and, when both carry a `subIndex`, the same `subIndex` (an atom owner matches any
  occurrence in its atom, and a sub-span owner matches an atom-level occurrence in
  its atom).
- `owned_old` is every record from `resolve_ownership(old_index, old_attribution)`,
  in that function's order, whose `file` is in the changed-file set and whose
  `owner` matches the `old` side of some changed block.
- `owned_new` is the same over `resolve_ownership(new_index, new_attribution)`
  against the `new` sides.
- Let the owned-file set be the `file` of every record in `owned_old` and
  `owned_new`. `unowned` is every code change, in tree-diff order, whose `path` is
  not in the owned-file set.
- Return the `Bundle` with the given `module`, the given `prompt_changes`, and the
  three assembled lists.

For a no-op changeset (no prompt changes and identical trees) every list is empty:
the bundle's code side is empty, which is exactly what the audit consumer asserts
for an expected-no-op.

## Rendering the bundle blob

Expose `bundle_bytes(bundle: &Bundle) -> Vec<u8>`, the bundle's blob payload: the
`store_hash::canonical_json` of the serialized bundle value. Expose
`bundle_blob_name(bundle: &Bundle) -> String`, the bundle's blob object name:
`store_hash::object_name(store_hash::ObjectKind::Blob, &bundle_bytes(bundle))`.
These do not reimplement canonical JSON or hashing; they call `store_hash`. A
bundle recovered from its canonical bytes through `validate_bundle` equals the
original.

## Fixtures the tests pin

These fixtures and hash constants are referenced by name in the test suite. The
hash constants are each a sixty-four-character string of a single repeated
character: `A` is sixty-four `a`, `B` sixty-four `b`, `C` sixty-four `c`, `D`
sixty-four `d`, and `S2`, `S3`, `S4` are sixty-four repetitions of the digits `2`,
`3`, `4` respectively. All are well-formed lowercase-hex tokens.

The block-index fixtures are built directly as `store_blocks::BlockIndex` values
(`seg_version` 1) with the atoms and sub-spans named; their `content_hash` tokens
are chosen to drive the alignment and are compared only for equality.

- **DIFF_INS**: old prompt `Alpha line.\nBeta line.\nGamma line.\n`, three atoms
  with content hashes `A`, `B`, `C` at byte ranges `[0,12)`, `[12,23)`, `[23,35)`
  and line ranges `(1,1)`, `(2,2)`, `(3,3)`, no sub-spans; new prompt
  `Zeta line.\nAlpha line.\nBeta line.\nGamma line.\n`, four atoms with content
  hashes `D`, `A`, `B`, `C` at byte ranges `[0,11)`, `[11,23)`, `[23,34)`,
  `[34,46)` and line ranges `(1,1)`, `(2,2)`, `(3,3)`, `(4,4)`, no sub-spans.
- **DIFF_SUBDIFF**: old prompt `A cat sat. A dog ran.\n`, one atom content hash
  `A` at `[0,22)` line `(1,1)` with two sub-spans, `subIndex` 0 content hash
  sixty-four `1`, bytes `[0,11)`, line `(1,1)`, and `subIndex` 1 content hash `S2`,
  bytes `[11,22)`, line `(1,1)`; new prompt `A cat sat. A fox ran.\n`, one atom
  content hash `B` at
  `[0,22)` line `(1,1)` with two sub-spans, `subIndex` 0 content hash sixty-four
  `1`, bytes `[0,11)`, line `(1,1)`, and `subIndex` 1 content hash `S3`, bytes
  `[11,22)`, line `(1,1)`. The shared first sub-span anchors; the second sub-span
  is a modified pair whose old text is `A dog ran.\n` and new text is
  `A fox ran.\n`.
- **DIFF_DEGRADE**: old prompt `Single line only.\n`, one atom content hash `A` at
  `[0,18)` line `(1,1)` with a single sub-span `subIndex` 0 content hash `S4`,
  bytes `[0,18)`, line `(1,1)` (one sub-span, so not reliable); new prompt
  `Single line only. And more text.\n`, one atom content hash `B` at `[0,33)` line
  `(1,1)` with two sub-spans, `subIndex` 0 content hash sixty-four `1`, bytes
  `[0,18)`, line `(1,1)`, and `subIndex` 1 content hash `S2`, bytes `[18,33)`,
  line `(1,1)`. The old side is not reliable, so the pair degrades to an atom-level
  modified block whose old text is `Single line only.\n` and new text is
  `Single line only. And more text.\n`.
- **DIFF_REMOVE**: old prompt `Alpha line.\nBeta line.\n`, two atoms content hashes
  `A`, `B` at `[0,12)`, `[12,23)`, lines `(1,1)`, `(2,2)`, no sub-spans; new prompt
  `Alpha line.\n`, one atom content hash `A` at `[0,12)` line `(1,1)`. The second
  atom is removed.
- **OWN_COARSEN**: an index with one atom (content hash `A`, bytes `[0,22)`, line
  `(1,1)`) and two sub-spans both on line 1 (`subIndex` 0 bytes `[0,11)` line
  `(1,1)`, `subIndex` 1 bytes `[11,22)` line `(1,1)`),
  and an `Attribution` (`module` `greeting`, `target` `rust`) with one entry
  `promptLines` `[1,1]`, `file` `greeting.rs`, `lines` `[1,1]`, `note`
  `whole line`. The entry overlaps both sub-spans of one atom, so ownership
  coarsens to `Atom` owner index 0.
- **OWN_UNIQUE**: an index with one atom (bytes `[0,22)`, line `(1,2)`) and two
  sub-spans on distinct lines (`subIndex` 0 bytes `[0,11)` line `(1,1)`, `subIndex`
  1 bytes `[11,22)` line `(2,2)`), and an
  `Attribution` with one entry `promptLines` `[2,2]`, `file` `greeting.rs`, `lines`
  `[5,7]`, `note` `second`. The entry overlaps only the second sub-span, so the
  owner is `SubSpan` atom 0 sub-index 1.
- **OWN_NOSUB**: an index with one atom (bytes `[0,10)`, line `(1,1)`) and no
  sub-spans, and an
  `Attribution` with one entry `promptLines` `[1,1]`, `file` `greeting.rs`, `lines`
  `[1,1]`, `note` `heading`. No sub-span overlaps, so ownership falls back to the
  atom, an `Atom` owner index 0.
- **BUNDLE_NOOP**: `module` `greeting`, empty prompt changes, an index and
  attribution on each side, and the same tree root on both sides (or `None` on
  both) so the tree diff is empty. Every bundle list is empty.
- **BUNDLE_RICH**: `module` `greeting`. Old index one atom (content hash `A`, bytes
  `[0,22)`, line `(1,2)`) with two sub-spans, `subIndex` 0 content hash sixty-four
  `1` bytes `[0,11)` line `(1,1)`, `subIndex` 1 content hash `S2` bytes `[11,22)`
  line `(2,2)`; new index one atom (content hash sixty-four `0`, differing from the
  old atom, bytes `[0,22)`, line `(1,2)`) with two sub-spans, `subIndex` 0 content
  hash sixty-four `1` bytes `[0,11)` line `(1,1)`, `subIndex` 1 content hash `S3`
  bytes `[11,22)` line `(2,2)`. Old prompt
  `A cat sat.\nA dog ran.\n`, new prompt `A cat sat.\nA fox ran.\n`. The prompt
  changes come from `diff_prompt`: one modified sub-span block, old text
  `A dog ran.\n` new text `A fox ran.\n`, both at line `(2,2)`. Old and new
  attribution each carry one entry `promptLines` `[2,2]`, `file` `greeting.rs`,
  `lines` `[2,2]`, `note` `greet`. The old tree has files `greeting.rs` (hash
  sixty-four `a`, mode 33188) and `extra.rs` (hash sixty-four `e`, mode 33188); the
  new tree has `greeting.rs` (hash sixty-four `b`, mode 33188) and `extra.rs` (hash
  sixty-four `f`, mode 33188); both files change. The build attributes
  `greeting.rs` to the changed sub-span on both sides (so it appears in `ownedOld`
  and `ownedNew`) and leaves `extra.rs` unowned. Its bundle blob bytes are exactly
  the pinned canonical bytes and its blob name is the pinned digest.
- **BD_EMPTY**: the `Bundle` value `module` `greeting` with all four lists empty.
  Its canonical bytes are exactly
  `{"module":"greeting","ownedNew":[],"ownedOld":[],"promptChanges":[],"unowned":[]}`
  followed by one newline; its blob name is
  `6dc9ca1a0fe393bbed56cce83d42aadded789fac58c3f5ef22d2c13bf25d1bdc`.
- **BD_RICH**: the `Bundle` value that `BUNDLE_RICH` builds. Its canonical bytes
  are the pinned rich-bundle literal and its blob name is
  `8e42bc109b1229962ccfcecb1aced8316d00145d46129e88e4c0fc71c7f2eee7`.
- **BUNDLE_MISSING_ROOT**: a `build_bundle` call whose `old_tree_root` is a
  sixty-four-hex name (use `D`) deliberately absent from `tree_objects`, so the
  tree diff fails and the build returns `MissingObject`.

## Test and code discipline

The frontmatter test suite is a contract, not a sketch. Each case in it is realized
by its own dedicated test function that exercises only that case, so the number of
dedicated tests is at least the number of frontmatter cases. Never fold two or more
cases into one shared test, and a single test that loops over a table of inputs
never counts as the dedicated test any of those inputs requires: such a combined
test may exist only as an extra. Cases that differ only in their input while
sharing an expected shape are still distinct cases, each owed its own dedicated
test.

Enumerate the case families by name, each owed its own dedicated verbatim test. The
wire-string cases: the three `ChangeKind` serialize strings `added`, `removed`,
`modified`; the two `BlockLevel` serialize strings `atom`, `subSpan`; and the two
deserialize cases (`added` to `ChangeKind::Added`, `subSpan` to
`BlockLevel::SubSpan`), each its own test even where a token is shared. The
byte-pinned bundle cases: the BD_EMPTY canonical-bytes case, the BD_EMPTY blob-name
case, the BD_EMPTY round-trip case, the BD_RICH canonical-bytes case, the BD_RICH
blob-name case, and the BD_RICH round-trip case, each its own test. Every case that
expects `Malformed` (the unknown top-level bundle field, the unknown changed-block
field, the unknown occurrence-side field, the unknown owner field, the unknown
ownership-record field, the unknown code-change field, the unknown attribution
top-level field, and the unknown ownership-entry field), the `MalformedHash` case,
every `InconsistentChange` case (the added block with an old side, the removed
block with a new side, the modified block missing its new side), every
`InconsistentOwner` case (the atom owner carrying a subIndex, the subSpan owner
missing its subIndex), every `InvalidLineRange` case (the occurrence side, the
attribution promptLines), and the `MissingObject` case, gets its own dedicated
test. The algorithmic cases: the insertion case DIFF_INS, the sub-span-diff case
DIFF_SUBDIFF, the atom-degradation case DIFF_DEGRADE, the removed-atom case
DIFF_REMOVE, the coarsening case OWN_COARSEN, the unique-sub-span case OWN_UNIQUE,
the no-sub-span fallback case OWN_NOSUB, the no-op bundle case BUNDLE_NOOP, and the
labelled-bundle case BUNDLE_RICH, each its own dedicated test.

Inside a case's dedicated test, hand the code exactly the fixture that case gives,
byte for byte, and assert its pinned expectation verbatim: no shorter or more
convenient stand-in, no re-derivation of a value the case pins as a literal, and no
weakening of a pinned equality into an inequality-only or recomputed check. The
byte-pinned bundle cases assert their exact literals: BD_EMPTY renders
`bundle_bytes` equal to
`{"module":"greeting","ownedNew":[],"ownedOld":[],"promptChanges":[],"unowned":[]}`
plus one newline and names its blob
`6dc9ca1a0fe393bbed56cce83d42aadded789fac58c3f5ef22d2c13bf25d1bdc`; BD_RICH renders
`bundle_bytes` equal to its pinned rich literal and names its blob
`8e42bc109b1229962ccfcecb1aced8316d00145d46129e88e4c0fc71c7f2eee7`. Where a case
pins bundle bytes, obtain them from `bundle_bytes` and compare to the literal;
where a case pins a blob name, obtain it from `bundle_blob_name` and compare to the
literal. The BD_EMPTY blob-name test asserts only that pinned digest, leaving the
canonical-bytes shape to the case that owns it. Each round-trip case builds its own
named bundle, renders its canonical bytes, recovers a `Bundle` through
`validate_bundle` over the parsed bytes, and asserts the recovered value equals the
original verbatim, never weakening that equality into a mere `is_ok` acceptance and
never substituting a lighter or neighboring fixture.

The rejection cases construct exactly the malformed JSON the case describes, built
by taking the named fixture's JSON and applying only the one described mutation
using that mutation's exact literal tokens, and assert the pinned error variant.
The mutation literal is transcribed verbatim, never paraphrased. Every extra-key
case inserts the key named `bogus` with the integer value `1`, exactly
`"bogus": 1`, never a renamed key such as `extra` and never a restyled value such
as the string `"nope"`, and no extra-key case discharges another. Each extra-key
case starts from its own named base fixture and inserts `bogus` at exactly its own
locus: the bundle top-level case starts from BD_EMPTY and adds the key at the object
top level; the changed-block case starts from BD_RICH and adds it to the single
`promptChanges` block; the occurrence-side case starts from BD_RICH and adds it to
that block's `old` side; the owner case starts from BD_RICH and adds it to the first
`ownedNew` record's `owner`; the ownership-record case starts from BD_RICH and adds
it to the first `ownedNew` record; the code-change case starts from BD_RICH and adds
it to the single `unowned` code change; the attribution top-level case starts from
the attribution object and adds it at the top level; and the ownership-entry case
starts from the attribution object and adds it to the single entry. These are eight
separate dedicated tests. The bundle top-level case never substitutes BD_RICH for
BD_EMPTY, and the ownership-record case never mutates `ownedOld` in place of the
first `ownedNew` record. The malformed-hash case sets the changed
block's old occurrence `contentHash` to exactly `"xyz"`. The named-substitution
prohibitions for this module's confusable tokens are strict: never write `added`
where a case pins `removed` or `modified`, nor `atom` where a case pins `subSpan`,
nor `ownedOld` where a case pins `ownedNew` (or the reverse), nor `oldHash` where a
case pins `newHash`, nor `promptLines` where a case pins `lines`, nor `lineStart`
where a case pins `lineEnd`, nor `atomIndex` where a case pins `subIndex`; each
confusable token is transcribed exactly as its case names it. The
`InconsistentChange` cases each build a bundle with one block: the added-with-old
block sets `change` `added` with both `old` and `new` present; the removed-with-new
block sets `change` `removed` with both present; the modified-missing-new block
sets `change` `modified` with only `old` present; each asserts `InconsistentChange`
and none discharges another. The `InconsistentOwner` cases mutate BD_RICH's first
`ownedNew` owner: the atom-with-subIndex case sets its `level` to `atom` while
keeping its `subIndex` `1`, and the subSpan-without-subIndex case removes its
`subIndex` while keeping `level` `subSpan`; each asserts `InconsistentOwner`. The
occurrence-side `InvalidLineRange` case sets the old side's `lineStart` to `9` with
`lineEnd` left at `2`; the attribution `InvalidLineRange` case sets an entry's
`promptLines` to `[4, 1]`; each asserts `InvalidLineRange` through the matching
validator (`validate_bundle` for the occurrence side, `validate_attribution` for
the attribution).

Each algorithmic case builds the exact fixture its case names and asserts the
returned value equals the pinned list exactly, element for element in the pinned
order, never weakening the equality into a length-only or membership check and
never reordering. The DIFF_INS case asserts a single added atom block at new atom
index 0 with new text `Zeta line.\n`, and asserts explicitly that no block mentions
the anchored atoms `A`, `B`, or `C`, so the no-churn property is proven by the
absence of any suffix change and not merely by a happy total. The DIFF_SUBDIFF case
asserts a single modified sub-span block at atom 0 sub-index 1 whose old text is
`A dog ran.\n` and new text is `A fox ran.\n`, and asserts the shared first
sub-span produced no block. The DIFF_DEGRADE case asserts a single modified
atom-level block at atom 0 whose old text is `Single line only.\n` and new text is
`Single line only. And more text.\n`, and asserts the block's `level` is `atom`,
never `subSpan`. The DIFF_REMOVE case asserts a single removed atom block at old
atom index 1 with old text `Beta line.\n`. The OWN_COARSEN case asserts a single
ownership record whose owner is an `Atom` owner at index 0, never a `SubSpan` owner,
proving the two-sentences-on-one-line coarsening. The OWN_UNIQUE case asserts a
single ownership record whose owner is a `SubSpan` owner at atom 0 sub-index 1. The
OWN_NOSUB case asserts a single ownership record whose owner is an `Atom` owner at
index 0. The BUNDLE_NOOP case asserts every bundle list, `promptChanges`,
`ownedOld`, `ownedNew`, and `unowned`, is empty, so the code side is empty. The
BUNDLE_RICH case asserts `ownedOld` and `ownedNew` each carry the one `greeting.rs`
record owned by the changed sub-span, and asserts `unowned` carries exactly the one
`extra.rs` code change, labelling the three sides distinctly. The
BUNDLE_MISSING_ROOT case passes an old tree root absent from the object map and
asserts `MissingObject`.

Closing mandate on one-to-one case fidelity. Every case in the frontmatter test
suite above, without exception, is realized by exactly one dedicated test that
hands the code that case's own fixture with its literal values copied verbatim from
the case, and asserts that case's own pinned expectation, neither narrower nor
recomputed. A test that inspects a different or narrower property than its case
declares, that swaps in a lighter or neighboring fixture, that weakens a pinned
equality into an `is_ok` or inequality-only check, or that reuses a sibling case's
values, does not discharge the case and leaves it untested. Two cases that share a
shape but differ in a fixture value or in the property asserted are two separate
cases, each owed its own verbatim test: the three `InconsistentChange` cases never
discharge one another, the two `InconsistentOwner` cases never discharge one
another, the two `InvalidLineRange` cases never discharge one another, the eight
extra-key `Malformed` cases never discharge one another, the DIFF_SUBDIFF sub-span
case never collapses into the DIFF_DEGRADE atom case, and the OWN_COARSEN atom-owner
case never reuses the OWN_UNIQUE sub-span-owner values. Supplemental tests beyond
the suite are named for what they add and are never counted as, nor substituted
for, any suite case's dedicated test. The number of dedicated tests is therefore at
least the number of frontmatter cases, and each case above is discharged by its own
verbatim test.

Write no explanatory line or block comments in the generated code, and no doc
comment on any private item. The crate keeps its module-level `//!` summary. Every
public type, every public enum variant, and every public function carries a `///`
doc comment restating its contract; a public struct field carries a `///` doc
comment only where its name alone does not convey the contract, and simply named
fields may carry none. The private helper functions and private constants of this
module carry no doc comment. Beyond the module summary and these public-item doc
comments the code carries no commentary of any kind. Use no em dashes anywhere in
the generated code, including inside string literals and doc comments.
