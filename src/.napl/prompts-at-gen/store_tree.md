# Store tree: git-style Merkle directory trees over generated files

This module defines the `tree` object kind of the NAPL content-addressed store,
the git-style Merkle directory tree over generated files, together with the pure
functions that build a tree from a flat file set and diff two trees. A tree is an
ordered set of entries, each naming one immediate child by its content-addressed
hash: a file child by its blob object name, a directory child by its subtree
object name. Because every directory entry carries the hash of its subtree, and
every subtree hash covers its own children's hashes, a single changed leaf
changes exactly one path of hashes from that leaf to the root, and a diff walks
only the hash-differing paths, in time proportional to the change rather than the
tree size. It is pure: no filesystem, no I/O, no clocks, no randomness. Bring in
`serde` and `serde_json`.

## Scope boundary: which object kind lives here

The store has six object kinds. This module owns exactly one of them, the `tree`
kind, whose serde types the neighboring `store_objects` module deliberately
deferred to this module. The other five kinds are out of scope here and are never
redefined in this crate: `blob`, `block-index`, `module-state`, `event`, and
`snapshot`. This module never references another object by structure; where it
names another object, whether a file's blob or a subtree, it uses that object's
content-addressed name, the sixty-four-character lowercase hexadecimal SHA-256
string. Trees are used for generated output only; they are the `generatedTree`
that a module-state references per target.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and
owned by the toolchain, leave it alone. Create this module as its own member crate
in a subdirectory named `store_tree/`: `store_tree/Cargo.toml` (package name
`store_tree`) and `store_tree/src/lib.rs`. Touch nothing outside `store_tree/`.
Ensure `cargo test` passes from the workspace root before finishing.

## Builds on the `store_hash` module of this workspace

This crate composes on the generated sibling crate **`store_hash`**
(`../store_hash`) for object naming, envelope framing, canonical JSON, and read
verification. Use its public API, do not reimplement its types or logic, and do
not depend on any hand-written crate. This module needs no content-digest helper
and does not bring in the `sha2` crate directly or the `hash` crate: every hash a
tree stores is either a caller-supplied object name or a subtree object name
produced by `store_hash`. The items this module uses from `store_hash`:

- `store_hash::ObjectKind`, whose variant `store_hash::ObjectKind::Tree` names
  this kind; its wire token `tree` comes from `store_hash`, never re-spelled here.
- `store_hash::canonical_json(value: &serde_json::Value) -> Vec<u8>`, the
  canonical JSON encoder (keys sorted recursively, compact, one trailing newline)
  that turns a serialized value into its canonical bytes.
- `store_hash::envelope_bytes(kind: store_hash::ObjectKind, payload: &[u8]) ->
  Vec<u8>` and `store_hash::object_name(kind: store_hash::ObjectKind, payload:
  &[u8]) -> String`, the typed envelope framing and the SHA-256 object name over
  those envelope bytes.
- `store_hash::verify_object(name: &str, bytes: &[u8]) ->
  Result<store_hash::VerifiedObject, store_hash::VerifyError>`, the read verifier
  the round-trip tests pass a freshly built object through;
  `store_hash::VerifiedObject` has public fields `kind: store_hash::ObjectKind`
  and `payload: Vec<u8>`.

## Content hashes are plain strings

Every content-addressed name a tree carries is a `String`, matching the rest of
the workspace, never a newtype. A well-formed object name is sixty-four lowercase
hexadecimal characters (`0` through `9`, `a` through `f`). The validator below
rejects any hash-typed field whose string is not exactly that shape. This module
never computes a hash except by delegating to `store_hash`.

## The tree object

Expose a public struct `Tree` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`,
`serde::Serialize`, and `serde::Deserialize`, with
`#[serde(deny_unknown_fields)]`), one directory level. It serializes as a JSON
object with exactly one field:

- `entries: Vec<TreeEntry>`, serde field name `entries`. The immediate children of
  this directory level in ascending name order, always present, an empty directory
  serializing as `[]`. The tree wraps its entries in an object rather than being a
  bare array so the top level rejects unknown fields and the format can grow a
  sibling field later without a name collision.

Expose a public struct `TreeEntry` (same derives, same
`#[serde(deny_unknown_fields)]`), one immediate child. Public fields:

- `name: String`, serde field name `name`. The child's single path component, not
  a multi-component path: it is never empty, never contains the byte `/` (`0x2F`),
  and is never the single dot `.` or the double dot `..`.
- `kind: EntryKind`, serde field name `kind`. Whether this child is a file or a
  directory.
- `hash: String`, serde field name `hash`. The child's content-addressed object
  name: a file child's blob object name, or a directory child's subtree object
  name. Sixty-four lowercase hex.
- `mode: u32`, serde field name `mode`. The child's POSIX file mode, in the numeric
  git-style form described next.

The canonical bytes of a tree therefore sort each entry's keys as `hash`, `kind`,
`mode`, `name`, and order the entries themselves by ascending `name`.

## The entry kind

Expose a public enum `EntryKind` (deriving `Debug`, `Clone`, `Copy`, `PartialEq`,
`Eq`, `serde::Serialize`, and `serde::Deserialize`), serializing as a single JSON
string. Pin each variant to its exact wire token; an input string outside this set
is a deserialization failure:

- `EntryKind::File` renders `file`.
- `EntryKind::Dir` renders `dir`.

## The mode constants

A tree entry's `mode` is the child's POSIX mode carried as a `u32` in the numeric
form git uses, the full mode including the file-type bits, so a single integer
distinguishes a regular file, an executable file, and a directory. Expose exactly
these three public constants, and constrain every entry's `mode` to one of them:

- `pub const FILE_MODE: u32 = 0o100644` (the decimal value `33188`), a regular
  file.
- `pub const EXEC_MODE: u32 = 0o100755` (the decimal value `33261`), an executable
  regular file.
- `pub const DIR_MODE: u32 = 0o040000` (the decimal value `16384`), a directory.

The mode and the kind are coupled: a `File` entry's mode must be `FILE_MODE` or
`EXEC_MODE`, and a `Dir` entry's mode must be `DIR_MODE`. Any other pairing, and
any mode value outside these three constants, is rejected by the validator below.

## The error type

Expose a public enum `StoreTreeError` (deriving `Debug`, `Clone`, `PartialEq`,
and `Eq`) with exactly these variants, one per failure mode of the functions
below:

- `Malformed(String)`, carrying the underlying deserialization message, for any
  structural or type failure surfaced by serde (an unknown field, a missing
  required field, an unknown `kind` token, a value of the wrong JSON type, an
  integer outside `u32`).
- `MalformedHash`, an entry `hash` that is not sixty-four lowercase hex.
- `EmptyName`, an entry whose `name` is the empty string.
- `InvalidName`, an entry whose `name` contains a `/`, or is `.` or `..`.
- `UnsortedEntries`, a tree whose entries are not in strictly ascending `name`
  order.
- `DuplicateName`, a tree with two entries sharing a `name`.
- `InvalidMode`, an entry whose `mode` does not match its `kind` under the coupling
  rule above, or a build input file whose mode is not `FILE_MODE` or `EXEC_MODE`.
- `InvalidPath`, a build input whose path is empty or has an empty, `.`, or `..`
  component.
- `PathConflict`, two build inputs where one path duplicates another, or where one
  path is a file at a location that another path uses as a directory prefix.
- `MissingObject`, a diff whose walk references a tree object name that the
  supplied object map does not contain.

Implement `std::fmt::Display` for `StoreTreeError` so a consumer can render a tree
failure as a bare, human-readable message that carries no `Debug` artifacts: no
variant name, no quotes, and no braces. Each variant renders exactly one
deterministic line. `Malformed` renders `malformed tree object: {message}`,
interpolating its carried deserialization message verbatim after the colon and a
single space. `MalformedHash` renders `tree entry hash is not sixty-four lowercase
hex`. `EmptyName` renders `tree entry name is empty`. `InvalidName` renders `tree
entry name contains a slash or is a dot component`. `UnsortedEntries` renders `tree
entries are not in ascending name order`. `DuplicateName` renders `tree has two
entries with the same name`. `InvalidMode` renders `tree entry mode does not match
its kind`. `InvalidPath` renders `build input path is empty or has a dot component`.
`PathConflict` renders `build input paths conflict`. `MissingObject` renders
`referenced tree object is missing from the object map`. This addition is purely
additive: the `Debug` derive is retained for the test assertions that pin variant
equality. The `Display` impl and its `fmt` method carry no doc comment, matching the
crate's existing trait-impl style.

## Validating a tree

Expose `validate_tree(value: serde_json::Value) -> Result<Tree,
StoreTreeError>`: deserialize the JSON value into a `Tree`, returning
`StoreTreeError::Malformed` (carrying serde's message) on any deserialization
failure, then apply these semantic checks, returning the first failure in exactly
this order:

- For each entry in array order, in this per-entry order: its `name` must be
  non-empty, else `StoreTreeError::EmptyName`; its `name` must not contain `/` and
  must be neither `.` nor `..`, else `StoreTreeError::InvalidName`; its `hash` must
  be a well-formed object name (sixty-four lowercase hex), else
  `StoreTreeError::MalformedHash`; its `mode` must match its `kind` under the
  coupling rule (a `File` mode is `FILE_MODE` or `EXEC_MODE`, a `Dir` mode is
  `DIR_MODE`), else `StoreTreeError::InvalidMode`.
- Then a single left-to-right pass over adjacent entry pairs enforces ordering and
  uniqueness: for each adjacent pair, if the two names are equal fail as
  `StoreTreeError::DuplicateName`, otherwise if the earlier name is greater than
  the later name (by byte-lexicographic comparison of the `name` strings) fail as
  `StoreTreeError::UnsortedEntries`.

Name comparison throughout this module is byte-lexicographic over the UTF-8 bytes
of the `name` strings, the same ordering canonical JSON uses for keys, so a tree
that validates is already in the order its canonical bytes present.

The struct deserialization is plain serde with `#[serde(deny_unknown_fields)]` on
both structs, so no hand-written deserializer is needed. This module uses no
adjacently tagged enum on purpose: serde does not enforce `deny_unknown_fields` on
the tag-and-content wrapper of an adjacently tagged enum, so such a shape would
demand a hand-written strict `Deserialize` to reject unknown fields, and this
module deliberately avoids that by keeping every type a plain derive.

## Naming a tree object through `store_hash`

Expose `tree_object_name(tree: &Tree) -> String`, the object's name: serialize the
value to a `serde_json::Value`, and return
`store_hash::object_name(store_hash::ObjectKind::Tree,
&store_hash::canonical_json(&value))`. This does not reimplement canonical JSON,
envelope framing, or hashing; it calls `store_hash`. The canonical bytes fed to
the envelope are exactly `store_hash::canonical_json` applied to the serialized
value, so a round-trip through `store_hash::verify_object` over the framed
envelope succeeds and reports `store_hash::ObjectKind::Tree`.

## Building a tree from a flat file set

A generated target's output is a flat set of files, each at a slash-separated
relative path, each already published as a blob and known by its blob object name,
each with a mode. Building turns that flat set into the nested tree objects that
represent it, computing every subtree's object name so the caller can publish
every object.

Expose a public struct `TreeFile` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`),
one build input. Public fields:

- `path: String`, the file's slash-separated relative path, for example `lib.rs`
  or `sub/inner.rs`.
- `hash: String`, the file's blob object name.
- `mode: u32`, the file's mode, which must be `FILE_MODE` or `EXEC_MODE`; a build
  input never carries `DIR_MODE`, because directories are synthesized, not
  supplied.

Expose a public struct `BuiltTree` (deriving `Debug`, `Clone`, `PartialEq`,
`Eq`), the build result. Public fields:

- `root: String`, the root tree object's name.
- `objects: std::collections::BTreeMap<String, Tree>`, every tree object the build
  produced, keyed by its object name: the root tree and every nested subtree. A
  `BTreeMap` is used so iteration is deterministic. Blobs are not included; the
  caller already holds them.

Expose `build_tree(files: &[TreeFile]) -> Result<BuiltTree, StoreTreeError>`. It
validates the inputs, then constructs the tree bottom-up:

- Validate the inputs one at a time in slice order, and within a single input
  validate its path before its mode: split the path on `/` into components; the path
  must be non-empty and every component must be non-empty and neither `.` nor `..`,
  else `StoreTreeError::InvalidPath`; then that same input's mode must be `FILE_MODE`
  or `EXEC_MODE`, else `StoreTreeError::InvalidMode`. Because an input's path is
  checked before its mode, a single input carrying both a bad path and a bad mode
  reports `StoreTreeError::InvalidPath`. (`build_tree` does not validate an input
  `hash`: hash validity is the caller's contract, and `build_tree` never returns
  `StoreTreeError::MalformedHash`. It copies each input `hash` verbatim into the
  entry it builds, so a built tree satisfies `validate_tree` only when every input
  `hash` is a valid sixty-four-character lowercase-hex object name; an input carrying
  a malformed `hash` yields a tree that `validate_tree` would reject as
  `MalformedHash`. The suite supplies only well-formed input hashes.)
- Detect path conflicts: two inputs with the identical path, or one input whose
  full path equals a strict directory prefix of another input's path (so one path
  names a file where another needs a directory), both fail as
  `StoreTreeError::PathConflict`. Both kinds of conflict raise the same variant, so
  which kind is detected first is unobservable and is not part of the contract; an
  implementation may detect either first, and no test depends on the choice.
- Construct each directory level from the inputs whose paths share that level's
  prefix. At each level, an input whose remaining path is a single component
  becomes a `File` entry named by that component, carrying the input's `hash` and
  `mode`. Inputs whose remaining path has more than one component are grouped by
  their next component into a child directory; recursively build that child level,
  name the resulting subtree through `tree_object_name`, and emit a `Dir` entry
  named by the component, carrying that subtree name as its `hash` and `DIR_MODE`
  as its `mode`. Every subtree, including the root, is inserted into `objects`
  keyed by its own `tree_object_name`.
- Sort every level's entries by ascending `name` before naming it, so a built tree
  over well-formed input hashes satisfies `validate_tree`, and the order of the input
  slice never affects the result.
- An empty input slice yields the empty tree: `root` is the empty tree's object
  name and `objects` contains exactly that one empty tree.

Building is total and deterministic given valid inputs: no LLM, no I/O, no
randomness. Its object names are exactly those `tree_object_name` produces for the
trees it builds, so a caller may publish every entry of `objects` under its key and
read them back through `store_hash::verify_object`.

## Diffing two trees

A diff reports, as a flat list of per-leaf changes, how one tree differs from
another, walking only the parts of the two trees whose hashes differ. It is the
Merkle payoff: an unchanged subtree, recognized because both sides carry the same
directory-entry `hash`, is skipped whole.

Expose a public enum `TreeChange` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`)
with exactly these variants, each naming a leaf file by its full slash-joined path
from the diff root:

- `TreeChange::Added { path: String, hash: String, mode: u32 }`, a file present in
  the new tree and not the old.
- `TreeChange::Removed { path: String, hash: String, mode: u32 }`, a file present
  in the old tree and not the new.
- `TreeChange::Modified { path: String, old_hash: String, old_mode: u32, new_hash:
  String, new_mode: u32 }`, a file present in both trees at the same path whose
  `hash` or `mode` differs between them.

Expose `diff_trees(old_root: Option<&str>, new_root: Option<&str>, objects:
&std::collections::BTreeMap<String, Tree>) -> Result<Vec<TreeChange>,
StoreTreeError>`. The two roots are object names, or `None` for a side that has no
tree at all (a target never generated, on the old side, or removed entirely, on
the new side). The `objects` map resolves every tree object name the walk needs,
the root and every subtree, on both sides; it is the in-memory provider for this
pure function. The walk:

- Resolve each non-`None` root through `objects` first, before any equal-roots
  check. A root name absent from the map fails as `StoreTreeError::MissingObject`,
  including the case where both roots are the same name and that name is absent, so
  `diff_trees(Some(x), Some(x), empty_map)` fails as `MissingObject` rather than
  returning an empty list. A `None` root is treated as an empty directory with no
  entries.
- After both roots have resolved, if `old_root` and `new_root` are both `Some` and
  equal, the trees are identical: return no changes without walking their entries.
- Compare the two directory levels by merging their entries on `name` in ascending
  order. For each name:
  - Present in the new level only: if it is a file, emit `Added` for it; if it is a
    directory, resolve its subtree and enumerate every leaf beneath it, emitting an
    `Added` per leaf at that leaf's full path.
  - Present in the old level only: symmetrically, emit `Removed` for the file, or a
    `Removed` per leaf beneath the directory.
  - Present in both: if both are files, emit `Modified` when the `hash` or the
    `mode` differs and nothing when both are equal; if both are directories with
    equal `hash`, skip the whole subtree (the Merkle prune); if both are
    directories with differing `hash`, resolve both subtrees and recurse into that
    child level; if one is a file and the other a directory, emit a `Removed` for
    the old side (the file, or every old leaf) and an `Added` for the new side (the
    file, or every new leaf).
- Resolving any directory entry's subtree, whether to recurse or to enumerate its
  leaves, that is absent from `objects` fails as `StoreTreeError::MissingObject`.
- Every full path is its ancestor directory names joined by `/` ending in the leaf
  name. Return all collected changes sorted by ascending `path` (byte-lexicographic
  over the path strings). Because a path names a single leaf, at most one change
  exists per path, so the ordering is total and deterministic.

Diffing computes no hashes and publishes nothing; it only reads the supplied trees
and compares their stored hashes. Renames are not a `TreeChange` variant: a file
whose content moved appears as a `Removed` at its old path and an `Added` at its
new path carrying the same `hash`, and a higher layer that wants rename detection
composes it on top of this raw path-level diff.

## Fixtures the tests pin

These fixtures and symbols are referenced by name in the test suite. The hash
constants are each a sixty-four-character string of a single repeated character:
`A` is sixty-four `a` characters, `B` sixty-four `b`, `C` sixty-four `c`, and `D`
sixty-four `d`. All are well-formed lowercase-hex object names. The modes named in
the suite are the three constants: `33188` is `FILE_MODE`, `33261` is `EXEC_MODE`,
and `16384` is `DIR_MODE`.

Object fixtures:

- **TR_EMPTY**: a `Tree` with no entries. Its canonical bytes are exactly
  `{"entries":[]}` followed by one newline; its envelope is `napl-store tree v1
  15\n` followed by those canonical bytes; its object name is
  `a8874cb576274d29e603d4e720fe336a01b8f7b1a75af221c6bbba9b4ed47898`.
- **TR_FLAT**: a `Tree` with two `File` entries in order, `{name: a.rs, kind: File,
  hash: A, mode: FILE_MODE}` and `{name: b.rs, kind: File, hash: B, mode:
  EXEC_MODE}`. Its canonical bytes are exactly
  `{"entries":[{"hash":"<A>","kind":"file","mode":33188,"name":"a.rs"},{"hash":"<B>","kind":"file","mode":33261,"name":"b.rs"}]}`
  followed by one newline; its envelope begins `napl-store tree v1 248\n`; its
  object name is
  `5261e5143f1c9d28a42242a93dde34caf3949409524beee39d77bc1e35844dc2`.
- **TR_NESTED**: a `Tree` with a `File` entry `{name: lib.rs, kind: File, hash: A,
  mode: FILE_MODE}` and a `Dir` entry `{name: sub, kind: Dir, hash: C, mode:
  DIR_MODE}`, in that order. Its object name is
  `fa9b36a98af04fdaa9450e0bc37bf207faa00b84a4583654f00dd7e82836630a`.

Build results the suite pins, computed by naming the built trees through
`tree_object_name` (verified against the reference values): the nested build over
files `lib.rs` (hash `A`, `FILE_MODE`) and `sub/inner.rs` (hash `B`, `FILE_MODE`)
produces a subtree `{entries: [{name: inner.rs, kind: File, hash: B, mode:
FILE_MODE}]}` named
`41a134a67bf30067699690165d522d171e7585177d5df0ae0e03850f90253065` and a root
`{entries: [{name: lib.rs, kind: File, hash: A, mode: FILE_MODE}, {name: sub, kind:
Dir, hash: <that subtree name>, mode: DIR_MODE}]}` named
`cb965100c5cc41bf5b918ee41261379fd920b409294cff6fc2b7e0d9281cd4d2`; the flat build
over files `a.rs` (hash `A`, `FILE_MODE`) and `b.rs` (hash `B`, `EXEC_MODE`)
produces exactly TR_FLAT and so is named
`5261e5143f1c9d28a42242a93dde34caf3949409524beee39d77bc1e35844dc2`; the empty build
produces TR_EMPTY, named
`a8874cb576274d29e603d4e720fe336a01b8f7b1a75af221c6bbba9b4ed47898`.

Diff fixtures are built in the test as trees plus an `objects` map that resolves
each tree by its own `tree_object_name`, and the roots passed to `diff_trees` are
those same names. Each fixture below names the trees by content; the test names
each through `tree_object_name`, inserts every tree the walk needs into the map,
and passes the corresponding root names:

- **FLAT_A**: a single-file tree `{a.rs, File, A, FILE_MODE}`.
- **FLAT_AB**: the two-file tree equal to TR_FLAT (`a.rs` hash `A` `FILE_MODE`;
  `b.rs` hash `B` `EXEC_MODE`).
- **FLAT_A_TO_B**: a single-file tree `{a.rs, File, B, FILE_MODE}` (same name as
  FLAT_A, different hash).
- **FLAT_A_EXEC**: a single-file tree `{a.rs, File, A, EXEC_MODE}` (same name and
  hash as FLAT_A, different mode).
- **FLAT_LIB**: a single-file tree `{lib.rs, File, A, FILE_MODE}`.
- **LIB_PLUS_DIR**: a tree with `{lib.rs, File, A, FILE_MODE}` and a `Dir` entry
  `sub` whose subtree is `{inner.rs, File, B, FILE_MODE}` and `{more.rs, File, C,
  FILE_MODE}`.
- **TWO_DIRS_OLD**: a tree with two `Dir` entries, `keep` whose subtree is `{x.rs,
  File, A, FILE_MODE}`, and `chg` whose subtree is `{y.rs, File, B, FILE_MODE}`.
- **TWO_DIRS_NEW**: the same tree except `chg`'s subtree is `{y.rs, File, C,
  FILE_MODE}`; the `keep` directory entry is byte-identical to TWO_DIRS_OLD's and
  so carries the same subtree hash.
- **X_FILE**: a single-file tree `{x, File, A, FILE_MODE}`.
- **X_DIR**: a tree with a single `Dir` entry `x` whose subtree is `{a.rs, File, B,
  FILE_MODE}`.
- **FLAT_B**: a single-file tree `{b.rs, File, B, FILE_MODE}`.
- **FLAT_A_AND_C**: a two-file tree `{a.rs, File, A, FILE_MODE}` and `{c.rs, File,
  C, FILE_MODE}`.
- **MISSING_ROOT**: a root object name (sixty-four lowercase hex, use `D`) that is
  deliberately not inserted into the `objects` map, so `diff_trees` fails as
  `MissingObject`.
- **DIR_WITH_MISSING_CHILD**: a tree with a single `Dir` entry `sub` whose `hash`
  is a sixty-four-hex name (use `D`) that is not inserted into the map, diffed
  against LIB_PLUS_DIR so the differing `sub` entry forces resolution of the absent
  subtree and fails as `MissingObject`.

## Test and code discipline

The frontmatter test suite is a contract, not a sketch. Each case in it is
realized by its own dedicated test function that exercises only that case, so the
number of dedicated tests is at least the number of frontmatter cases. Never fold
two or more cases into one shared test, and a single test that loops over a table
of inputs never counts as the dedicated test any of those inputs requires: such a
combined test may exist only as an extra. Cases that differ only in their input
while sharing an expected value are still distinct cases, each owed its own
dedicated test. In particular, each wire-string case gets its own test: the two
`EntryKind` serialize cases (`file`, `dir`) and the two `EntryKind` deserialize
cases are each their own dedicated test. Likewise every case that expects
`Malformed` (the unknown top-level field, the missing entries, the wrong-typed
entries, the unknown entry field, the missing hash, the missing name, the unknown
kind token, the wrong-typed mode, and the mode over the u32 range), every case that
expects `MalformedHash`, `EmptyName`, `InvalidName`, `UnsortedEntries`,
`DuplicateName`, `InvalidMode`, `InvalidPath`, `PathConflict`, or `MissingObject`,
gets its own dedicated test whatever shared loop may also exist as an extra. Each
integer-width case pins its exact literal integer in its own test: `4294967296` for
a mode one past the u32 range rejected as `Malformed`, and `4294967295` for the
largest-u32 mode rejected as `InvalidMode` (the largest u32 parses as an integer
but is not one of the three mode constants). Each mode-constant case pins its exact
decimal literal in its own dedicated test: `FILE_MODE` equals `33188`, `EXEC_MODE`
equals `33261`, and `DIR_MODE` equals `16384`, one test per constant, none
discharging another.

Inside a case's dedicated test, hand the code exactly the fixture that case gives,
byte for byte, and assert its pinned expectation verbatim: no shorter or more
convenient stand-in, no re-derivation of a value the case pins as a literal, and no
weakening of a pinned equality into an inequality-only or recomputed check. The
byte-pinned object cases assert their exact literals: TR_EMPTY canonicalizes to
`{"entries":[]}` plus one newline, names to
`a8874cb576274d29e603d4e720fe336a01b8f7b1a75af221c6bbba9b4ed47898`, and frames the
envelope `napl-store tree v1 15\n{"entries":[]}\n`; TR_FLAT canonicalizes to its
pinned bytes, names to
`5261e5143f1c9d28a42242a93dde34caf3949409524beee39d77bc1e35844dc2`, and frames the
complete envelope, the header `napl-store tree v1 248\n` followed by its pinned
canonical bytes, asserted in full as TR_EMPTY is and never a prefix comparison;
TR_NESTED canonicalizes to its
pinned bytes and names to
`fa9b36a98af04fdaa9450e0bc37bf207faa00b84a4583654f00dd7e82836630a`. Where a case
pins canonical bytes, obtain them as `store_hash::canonical_json` applied to the
serialized value and compare to the literal; where a case pins an object name,
obtain it from `tree_object_name` and compare to the literal; where a case pins
envelope bytes, frame them through `store_hash::envelope_bytes` over the canonical
payload and compare to the literal.

A dedicated test asserts only its own case and nothing more: the TR_EMPTY name test
asserts only that pinned digest, leaving the canonical-bytes shape to the case that
owns it, and the TR_FLAT name test asserts only that pinned digest. Each verifier
round-trip case builds the exact fixture its own case names, never a heavier or
different fixture substituted for it: the empty-tree verifier case builds TR_EMPTY
and the nested-tree verifier case builds TR_NESTED; each names its object through
`tree_object_name`, frames its envelope through `store_hash::envelope_bytes` over
its canonical payload, and asserts `store_hash::verify_object` returns success
carrying `store_hash::ObjectKind::Tree`. Each round-trip-equal case builds its own
named fixture, serializes it, recovers it through `validate_tree`, and asserts the
recovered value equals the original verbatim, never weakening that equality into a
mere `is_ok` acceptance and never substituting a lighter or neighboring fixture:
the TR_EMPTY round-trip builds TR_EMPTY, the TR_FLAT round-trip builds TR_FLAT, and
the TR_NESTED round-trip builds TR_NESTED.

The rejection cases construct exactly the malformed JSON the case describes, built
by taking the named fixture's JSON and applying only the one described mutation
using that mutation's exact literal tokens, and assert the pinned error variant.
The mutation literal is transcribed verbatim from the case, never paraphrased into
a more convenient stand-in, because the exact bytes are the point of the test. In
particular: the extra-key cases (the unknown top-level field on TR_FLAT and the
unknown entry field on TR_FLAT's first entry) each insert the key named `bogus`
with the integer value `1`, exactly `"bogus": 1`, never a renamed key and never a
restyled value, and neither discharges the other; the unknown-kind case sets the
first entry's `kind` to the exact token `symlink`; the wrong-typed-mode case sets
`mode` to the JSON string `"33188"`; the wrong-typed-entries case sets `entries` to
the JSON number `1`; the malformed-hash case sets the first entry's `hash` to
exactly `"xyz"`; the empty-name case sets the first entry's `name` to the empty
string; the slash-name, dot-name, and dotdot-name cases set the first entry's
`name` to exactly `a/b`, `.`, and `..` respectively, each its own dedicated
`InvalidName` test and none discharging another; the unsorted case swaps TR_FLAT's
two entries so `b.rs` precedes `a.rs`, reaching `UnsortedEntries`; the duplicate
case sets TR_FLAT's second entry `name` to `a.rs` so the two names are equal,
reaching `DuplicateName`; the file-with-dir-mode case sets TR_FLAT's first entry
`mode` to `16384` with its kind left `file`, the dir-with-file-mode case sets
TR_NESTED's `sub` entry `mode` to `33188` with its kind left `dir`, the
unrecognized-mode case sets a file entry `mode` to `33152`, and the largest-u32
case sets a file entry `mode` to `4294967295`, each its own `InvalidMode` test.

Each build case builds the exact `TreeFile` list its fixture names, in the order
the fixture lists them, and asserts every value the case pins. The unsorted-flat
build passes its two files in the order `b.rs` then `a.rs` and asserts the result's
`root` equals
`5261e5143f1c9d28a42242a93dde34caf3949409524beee39d77bc1e35844dc2`, that its
`objects` map contains exactly that one key, and that the root tree's entries are
`a.rs` then `b.rs` in that sorted order with the pinned kinds, hashes, and modes;
it never asserts the input order survives. The nested build passes `lib.rs` and
`sub/inner.rs` and asserts the root name
`cb965100c5cc41bf5b918ee41261379fd920b409294cff6fc2b7e0d9281cd4d2`, the subtree
name `41a134a67bf30067699690165d522d171e7585177d5df0ae0e03850f90253065`, that
`objects` contains exactly those two keys, and the complete pinned `root_entries`
list in order, asserting every field of every root entry and not merely one of
them: the first entry is `lib.rs` as a `File` with hash `A` and `FILE_MODE`, and
the second entry is `sub` as a `Dir` carrying the subtree name as its `hash` and
`DIR_MODE` as its `mode`; and it asserts the subtree's single entry is
`inner.rs` as a `File` with hash `B` and `FILE_MODE`. The directory-mode build case
is distinct: it passes the same two-file build input the nested build names,
`lib.rs` (hash `A`, `FILE_MODE`) and `sub/inner.rs` (hash `B`, `FILE_MODE`), never
`sub/inner.rs` alone nor any lighter single-file input, and asserts only that the
synthesized `sub` entry is a `Dir` with `mode` `16384`. The empty build asserts the `root` is
`a8874cb576274d29e603d4e720fe336a01b8f7b1a75af221c6bbba9b4ed47898`, that `objects`
holds exactly that one empty tree, and that the root tree has no entries. The
build-rejection cases each pass exactly the pinned input list and assert the pinned
error: the empty-component path `sub//inner.rs` and the dot-component path
`sub/./inner.rs` each reach `InvalidPath` in their own test; the file-versus-prefix
inputs `a` and `a/b` reach `PathConflict`; the duplicate inputs `a.rs` and `a.rs`
reach `PathConflict`; the input file with `mode` `16384` reaches `InvalidMode`; and
the input file with `mode` `33152` reaches `InvalidMode`.

Each diff case builds the exact old and new fixtures its case names, wires the
`objects` map by naming every tree the walk touches through `tree_object_name`,
passes the matching root names (or `None` where the case names `none`), and asserts
the returned `Vec<TreeChange>` equals the pinned list exactly, element for element
in the pinned order, never weakening the equality into a length-only or membership
check and never reordering. The identical-tree case passes the same root on both
sides and asserts an empty change list. The added-file, removed-file,
modified-by-hash, and modified-by-mode cases each assert their single pinned
change, and the modified-by-mode case asserts the change is a `Modified` carrying
the same hash on both sides with `old_mode` `33188` and `new_mode` `33261`, never
an `Added` plus `Removed`. The subtree-prune case builds TWO_DIRS_OLD and
TWO_DIRS_NEW, asserts the only change is `Modified` at path `chg/y.rs` from hash `B`
to hash `C`, and asserts explicitly that no change mentions the pruned `keep`
subtree, so the Merkle prune is proven by the absence of any `keep/x.rs` change and
not merely by a happy total. The added-directory and removed-directory cases assert
one change per leaf, `sub/inner.rs` before `sub/more.rs` in ascending path order.
The file-to-directory case asserts a `Removed` at path `x` and an `Added` at path
`x/a.rs`, in that ascending path order. The absent-old-root case diffs `None` as
`old_root` against FLAT_AB as `new_root` and asserts exactly FLAT_AB's two flat
leaves are `Added`, `a.rs` hash `A` mode `33188` then `b.rs` hash `B` mode `33261`
in ascending path order, never a heavier or nested fixture such as LIB_PLUS_DIR
substituted for FLAT_AB; the absent-new-root case diffs FLAT_AB as `old_root`
against `None` as `new_root` and asserts exactly those same two leaves are
`Removed`, `a.rs` hash `A` mode `33188` then `b.rs` hash `B` mode `33261`, again
never substituting a different fixture for FLAT_AB. The missing-root case
diffs `MISSING_ROOT` as `old_root` against FLAT_AB as `new_root`, building FLAT_AB
as its own new fixture and never substituting FLAT_A or any lighter fixture for it,
and asserts `MissingObject`; the
missing-child case diffs `DIR_WITH_MISSING_CHILD` against LIB_PLUS_DIR so the
differing directory entry forces resolution of an absent subtree and asserts
`MissingObject`. The ascending-order case builds FLAT_B and FLAT_A_AND_C and asserts
the changes are exactly `Added a.rs`, `Removed b.rs`, `Added c.rs` in that path
order, proving the result is sorted by path across mixed change kinds.

Closing mandate on one-to-one case fidelity. Every case in the frontmatter test
suite above, without exception, is realized by exactly one dedicated test that
hands the code that case's own fixture with its literal values copied verbatim from
the case, and asserts that case's own pinned expectation, neither narrower nor
recomputed. A test that inspects a different or narrower property than its case
declares, that swaps in a lighter or neighboring fixture, that weakens a pinned
equality into an `is_ok` or inequality-only check, or that reuses a sibling case's
values, does not discharge the case and leaves it untested. Two cases that share a
shape but differ in a fixture value or in the property asserted are two separate
cases, each owed its own verbatim test: the slash-name, dot-name, and dotdot-name
`InvalidName` cases never discharge one another; the file-with-dir-mode,
dir-with-file-mode, unrecognized-mode, and largest-u32 `InvalidMode` cases never
discharge one another; the unsorted-entries case never discharges the
duplicate-name case; the added-directory case never discharges the added-file case;
and the mode-only `Modified` case never collapses into an add-and-remove pair.
Supplemental tests beyond the suite are named for what they add and are never
counted as, nor substituted for, any suite case's dedicated test. The number of
dedicated tests is therefore at least the number of frontmatter cases, and each
case above is discharged by its own verbatim test.

Beyond the suite, one dedicated supplemental test per `StoreTreeError` variant
asserts that variant's exact `Display` line verbatim through `to_string()`: a
`Malformed("bad")` renders `malformed tree object: bad`, `MalformedHash` renders
`tree entry hash is not sixty-four lowercase hex`, `EmptyName` renders `tree entry
name is empty`, `InvalidName` renders `tree entry name contains a slash or is a dot
component`, `UnsortedEntries` renders `tree entries are not in ascending name
order`, `DuplicateName` renders `tree has two entries with the same name`,
`InvalidMode` renders `tree entry mode does not match its kind`, `InvalidPath`
renders `build input path is empty or has a dot component`, `PathConflict` renders
`build input paths conflict`, and `MissingObject` renders `referenced tree object is
missing from the object map`. Each of these ten is its own dedicated test asserting
only its own line, and none replaces or subsumes a suite case.

Write no explanatory line or block comments in the generated code, and no doc
comment on any private item. The crate keeps its module-level `//!` summary, and a
`///` doc comment restating this prompt's contract belongs only on a public item,
the public types, their public fields, the public enum variants, and the public
functions, where it earns its place. A public struct field carries a `///` doc
comment only where its name alone does not convey the contract, and simply named
fields may carry none. The private helper functions and private constants of this
module carry no doc comment. Beyond the module summary and these public-item doc
comments the code carries no commentary of any kind. Use no em dashes anywhere in
the code this module authors, including inside string literals and doc comments.
This rule governs authored code only; it does not reach the toolchain-emitted
generation banner on the first line of the output file, which this module does not
write.
