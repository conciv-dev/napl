# Directory snapshots: the filesystem walk, plus the store-tree observer

This module is the CLI's snapshot seam: it walks a directory tree and records
either the content **hash** or the raw **content** of every file that survives the
exclusion filter, keyed by absolute path, and, in the store-backed variant, it also
observes a target's on-disk generated tree as a single content-addressed store tree
name. It is an **I/O shell**, not a pure module, it reads the real filesystem, so it
declares no given/expect corpus; its behavior is pinned by the conformance suite
(snapshots underlie the drift and heal scenarios) and by its own filesystem walk
tests. The pure snapshot comparison and the pure exclusion predicate live in
separate crates and are not part of this module.

The functions return `Result<T, String>` where the `String` is the bare I/O error
message; the CLI shell that wraps this module maps that string into its own error
type unchanged.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and
owned by the toolchain, leave it alone. Create this module as its own member
crate in a subdirectory named `snapshot_io/`: `snapshot_io/Cargo.toml` (package
name `snapshot_io`) and `snapshot_io/src/lib.rs`. Touch nothing outside
`snapshot_io/`. Ensure `cargo test` passes from the workspace root before
finishing.

The generated Rust carries zero ordinary code comments: no `//` line comments and
no `/* */` block comments anywhere, in runtime code or tests. The code must be
self-explanatory. Where a note earns its place it is a `///` doc-comment on a
public item only, matching the workspace convention; every other explanation of
how or why the code works is omitted rather than written as a comment. Use no em
dashes anywhere in the generated code, including inside string literals and doc
comments.

## Builds on four modules of this workspace

Use each module's public API, do not reimplement its types or logic, and do not
depend on any hand-written crate.

- **`hash`** (`../hash`): `content_hash(content: &str) -> String` computes the
  content hash recorded for a file in the hash snapshot.
- **`snapshot_filter`** (`../snapshot_filter`): `SnapshotFilter` is the exclusion
  predicate. `is_excluded_dir(&self, name: &str) -> bool` decides whether a
  directory is skipped; `is_excluded_file(&self, name: &str, at_root: bool) ->
  bool` decides whether a file is skipped, where `at_root` is whether the file sits
  directly in the snapshot's root directory (some exclusions apply only at the
  root). `make_filter(exclude_dirs, exclude_files, exclude_root_files,
  exclude_suffixes: &[String]) -> SnapshotFilter` builds one (used by the tests).
- **`store_hash`** (`../store_hash`): the store's object naming. It uses
  `store_hash::ObjectKind` (the variant `store_hash::ObjectKind::Blob`) and
  `store_hash::object_name(kind: store_hash::ObjectKind, payload: &[u8]) -> String`.
  A file's store blob name is
  `store_hash::object_name(store_hash::ObjectKind::Blob, file_bytes)` over the
  file's raw bytes; this module never hand-rolls a SHA-256 and never reuses the
  `hash::content_hash` scheme for the store tree.
- **`store_tree`** (`../store_tree`): the store's generated-tree builder. It uses
  `store_tree::TreeFile` (public fields `path: String`, `hash: String`, `mode:
  u32`), `store_tree::BuiltTree` (public field `root: String`, the built root tree
  object's name), `store_tree::build_tree(files: &[store_tree::TreeFile]) ->
  Result<store_tree::BuiltTree, store_tree::StoreTreeError>` which builds the nested
  tree bottom-up and names every subtree, `store_tree::StoreTreeError`, and the mode
  constants `store_tree::FILE_MODE` (the value `33188`, a regular file) and
  `store_tree::EXEC_MODE` (the value `33261`, an executable regular file). This
  module builds the observed tree through `build_tree` and never reimplements tree
  construction, entry ordering, or subtree naming.

## The walk

Both snapshot functions perform the same recursive walk of a directory tree,
differing only in what they record per file. Walk semantics:

- Read the directory's entries. **If the directory cannot be read for any reason,
  treat it as empty** and record nothing from it (this is not an error, a snapshot
  of a path that cannot be read yields no entries). Reading an individual entry, or
  querying its file type, that fails is propagated as an `Err` (its I/O error
  rendered as a string).
- For each entry that is a **directory**: skip it if the filter excludes that
  directory name; otherwise descend into it. Entries below the root are never "at
  root".
- For each entry that is a **file**: skip it if the filter excludes it (passing
  whether the file is at the root); otherwise read the file to a string
  (propagating any I/O error as a string) and record it under the file's absolute
  path as a lossy-UTF-8 string key. For a hash snapshot record `content_hash` of
  the content; for a content snapshot record the raw content.

The top-level call is "at root"; recursive descent is not. Because the records are
keyed in a sorted map, the result is ordered by path.

## `snapshot_hashes(dir, filter)`

`snapshot_hashes(dir: &std::path::Path, filter: &snapshot_filter::SnapshotFilter)
-> Result<std::collections::BTreeMap<String, String>, String>`: walk `dir` and
record each surviving file's **content hash** keyed by its absolute path.

## `snapshot_contents(dir, filter)`

`snapshot_contents(dir: &std::path::Path, filter:
&snapshot_filter::SnapshotFilter) -> Result<std::collections::BTreeMap<String,
String>, String>`: walk `dir` and record each surviving file's **raw content**
keyed by its absolute path.

## The store-tree observer

The store rewrite replaces the drift authority's on-disk sampling: a target's
current generated files are observed as a single content-addressed store tree name,
which the reducer's `classify` compares against the head-recorded `generatedTree`
to decide drift, and which a status or LSP consumer carries as the `generated_tree`
field of a `store_reduce::Observed`. The raw walk survives here for exactly this
working-tree scanning; the tree naming is delegated to `store_tree`, so the observed
tree is named in the exact scheme the store uses.

Expose `observe_generated_tree(dir: &std::path::Path, filter:
&snapshot_filter::SnapshotFilter) -> Result<Option<String>, String>`. It walks
`dir` under the same exclusion filter and the same walk semantics as the two
snapshot functions above (an unreadable directory treated as empty and never an
error, an entry-read or file-type failure propagated as its I/O error string),
collecting one `store_tree::TreeFile` per surviving file, then names the built tree:

- **Path**: the file's path relative to `dir`, as a slash-separated string with no
  leading slash, in the exact path space `store_tree` reports and the head
  `generatedTree` addresses (for example `greeting/src/lib.rs` for a file at
  `dir/greeting/src/lib.rs`). It is the path descended from `dir` joined by the
  forward slash byte, never an absolute path and never the platform separator.
- **Hash**: the file's store blob name,
  `store_hash::object_name(store_hash::ObjectKind::Blob, file_bytes)`, over the
  file's **raw bytes** read from disk (never a lossy-UTF-8 re-encoding and never the
  `hash::content_hash` scheme), so a byte-identical on-disk file and head blob get
  the identical name. A file-read I/O failure while reading the bytes is propagated
  as its I/O error string.
- **Mode**: `store_tree::EXEC_MODE` when the file's on-disk metadata carries the
  owner-executable permission bit, and `store_tree::FILE_MODE` otherwise. This is
  the mode the observed tree entry records so its name matches the head
  `generatedTree` that the gen writer built for the same files. PIN-AT-GEN: the gen
  writer's exact generated-tree mode rule is not yet a committed prompt (it rides
  the store-backed `cmd_gen_io` transaction protocol), so this executable-bit rule
  is gen-verified against that writer's mode rule at gen time, and the observer and
  the writer must agree on the mode of a file so an unchanged tree names identically
  on both sides.

When the walk collects **no** surviving file (the directory is absent, unreadable,
or holds no file the filter keeps), return `Ok(None)`: the target has no generated
tree on disk, which is exactly the `None` a `store_reduce::Observed.generated_tree`
carries for an absent target and which the reducer reads as drift against a head
that does hold a tree. This `None` is distinct from the name of the empty tree:
the observer never returns the empty tree's name, it returns `None`.

Otherwise call `store_tree::build_tree(&files)` over the collected files and return
`Ok(Some(built.root))`, the built root tree object's name. A
`store_tree::StoreTreeError` from `build_tree` is returned as its `Err`, rendered
through the error's `Debug` representation as the string, since a build failure over
real generated files (a path conflict or an unexpected mode) is a store-shape fault,
not a bare I/O error; a well-formed generated directory never reaches it.

This module builds no tree object itself beyond calling `build_tree`, publishes
nothing (the caller that commits a tree publishes it), and hashes nothing except by
delegating to `store_hash` and `store_tree`.

### Who reads this observer

The observer is the working-tree scan the store-backed status and language-server
classifiers inject, so its signature is the contract those consumers pin at gen
time:

- `statusclass_io::classify` receives it as `observe: &dyn Fn(&str) ->
  Result<Option<String>, String>`, its argument the target name and its result the
  target's on-disk generated-tree store name; the CLI shell binds that closure by
  resolving the target's generated directory and calling `observe_generated_tree`
  over it.
- `cmd_status_io::run` receives it as `observe: &dyn Fn(&str, &str) ->
  Result<Option<String>, String>`, its arguments the module and target names,
  forwarded per module to `statusclass_io`; the CLI shell binds it the same way.
- `lsp_state_io::classify_prompt` builds a `store_reduce::Observed` whose
  `generated_tree` is this same observed store tree name of the target's on-disk
  generated tree.

The module produces the tree name; the caller resolves a module and target to the
on-disk directory and binds the closure. That module-and-target to directory
resolution is the wrapping CLI or LSP shell's job through `paths_core`, not this
module's.

## Filesystem walk tests to include

Write the crate's own `#[cfg(test)]` tests against unique temporary directories,
building filters with `snapshot_filter::make_filter`. Each behavior below is
realized by its own dedicated test function that exercises only that behavior; a
single test that loops over a table of inputs never counts as the dedicated test
any of those inputs requires, and two behaviors that share a shape but differ in the
property asserted are two separate tests, each owed its own. Never weaken a pinned
equality into an `is_ok`, an `is_some`, or a length-only check where the behavior
pins a value, and never substitute a lighter or neighboring fixture for the one a
behavior names.

The surviving snapshot behaviors, each its own dedicated test:

- Excluded dirs, files, and suffixes are omitted from a hash snapshot: in a
  directory holding `keep.ts`, `AGENTS.md`, `types.d.ts`, and a `node_modules/` with
  `dep.js`, a hash snapshot with `node_modules` excluded, `AGENTS.md` excluded, and
  `.d.ts` excluded as a suffix records only `keep.ts`.
- Root-only exclusions keep nested namesakes: in a directory holding a root
  `Cargo.toml`, a `member/Cargo.toml`, and a `member/lib.rs`, a hash snapshot with
  `Cargo.toml` as a root-only excluded file omits the root `Cargo.toml` but keeps
  both `member/Cargo.toml` and `member/lib.rs`.

The store-tree observer behaviors, each its own dedicated test, every observed name
compared for equality against the name the upstream builders produce over the same
inputs so that no intermediate object name is transcribed and no digest is written
by hand:

- A flat generated directory names its observed tree exactly as `store_tree::build_tree`
  does over the equivalent inputs. Build a directory holding two regular files at
  known relative paths with known bytes, call `observe_generated_tree` over it, and
  assert its `Some` name equals the `root` of `store_tree::build_tree` over the
  `store_tree::TreeFile` list built from those same relative paths, each file's
  `store_hash::object_name(store_hash::ObjectKind::Blob, file_bytes)`, and
  `store_tree::FILE_MODE`. The name is asserted as a whole equal to the built root,
  never a prefix and never a recomputed digest literal.
- A nested generated directory resolves its observed tree through the built nested
  tree: a directory holding a root file and a file one subdirectory deep observes the
  same `root` name `store_tree::build_tree` produces over the two `store_tree::TreeFile`
  inputs at the flat and the nested relative paths, proving the observed path space is
  target-relative and slash-joined.
- The observer honors the exclusion filter exactly as the snapshots do: an observed
  directory that also holds an excluded file (an excluded suffix or an excluded
  directory) names the same tree as `store_tree::build_tree` over only the surviving
  files, so the excluded file contributes no entry and does not change the name.
- An absent directory observes `None`: `observe_generated_tree` over a path that does
  not exist returns `Ok(None)`, and an existing directory holding no surviving file
  (every file excluded) also returns `Ok(None)`, its own dedicated test, and neither
  returns the empty tree's name.
- The executable-bit mode rule is pinned: a directory holding one file whose on-disk
  owner-executable bit is set observes the name `store_tree::build_tree` produces with
  that file at `store_tree::EXEC_MODE`, and a sibling directory holding the same-named
  file with the bit clear observes the name built with `store_tree::FILE_MODE`, two
  distinct dedicated tests proving the observed mode follows the on-disk permission bit
  and neither discharges the other. Guard these two tests to the Unix families where the
  owner-executable bit is expressible, so the suite stays green on a platform without it.
- The observed tree names an unchanged directory identically across two observations:
  observing the same directory twice yields the same `Some` name, proving the walk is
  deterministic and order-independent.

Each observer test builds its own temporary directory, writes its own files with their
exact bytes and modes, and asserts the observed name equals the name computed from the
upstream `store_tree` and `store_hash` builders over the same inputs, never a shorter or
more convenient stand-in and never a transcribed hash. Supplemental tests beyond these
behaviors are named for what they add and are never counted as, nor substituted for, any
behavior's dedicated test.
