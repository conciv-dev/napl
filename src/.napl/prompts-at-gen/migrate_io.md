# Migrate io: the command shell that reads the legacy ledger and writes the staged store

This module is the filesystem shell over the pure `migrate_core` brain. It is the
whole disk-facing surface of the one-shot ledger migration: it reads the legacy
`journal.jsonl` and `map.json`, runs the audit that the maintainer sanctions, and,
on a clean tree that is no worse than the sanctioned report, seeds the migrated
store's module-states from the current working files and materializes the staged
store into a sibling directory in the design-frozen on-disk layout. Every operation
is deterministic and tempdir-testable: the root and the destination are handed in as
paths, the dirty-tree signal and the sanctioned baseline are handed in as values, no
wall clock is read, and no randomness is used. All classification, report rendering,
object framing, and store assembly are delegated to `migrate_core`; this module owns
only the reading of inputs, the walking of working files, and the writing of the
staged store.

Bring in `serde` and `serde_json`.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned
by the toolchain, leave it alone. Create this module as its own member crate in a
subdirectory named `migrate_io/`: `migrate_io/Cargo.toml` (package name
`migrate_io`) and `migrate_io/src/lib.rs`. Touch nothing outside `migrate_io/`.
Ensure `cargo test` passes from the workspace root before finishing.

## Builds on seven modules of this workspace

This crate composes on seven generated sibling crates. Use each one's public API, do
not reimplement its types or logic, and do not depend on any hand-written crate. Do
not bring in the `sha2` crate directly; all hashing goes through `store_hash`. Do
not reimplement journal parsing, classification, report rendering, object framing, or
store assembly; all of those come from `migrate_core`. Five of these are production
dependencies used by the module body; the last two, `store_reduce` and `store_io`, are
consumed only by the downstream-consumability integration test, which reads the store
this module materializes back through the real reducer.

- **`migrate_core`** (`../migrate_core`) is the pure brain. It uses
  `migrate_core::parse_journal(text: &str) -> migrate_core::ParsedJournal`,
  `migrate_core::ParsedJournal`, `migrate_core::AuditResult` (whose public fields now
  include `current_state_only: Vec<String>`, the inventory modules absent from the
  journal), `migrate_core::audit(journal: &migrate_core::ParsedJournal, current_hashes:
  &std::collections::BTreeMap<String, String>, inventory:
  &std::collections::BTreeSet<String>) -> migrate_core::AuditResult`,
  `migrate_core::render_audit_report(result:
  &migrate_core::AuditResult) -> String`, `migrate_core::compare_to_sanctioned(current:
  &migrate_core::AuditResult, sanctioned: &migrate_core::AuditResult) ->
  migrate_core::MigrateDecision` with its variants `migrate_core::MigrateDecision::Proceed`
  and `migrate_core::MigrateDecision::Abort(Vec<String>)`,
  `migrate_core::build_staged_store(journal: &migrate_core::ParsedJournal, audit:
  &migrate_core::AuditResult, seeds: &std::collections::BTreeMap<String,
  store_objects::ModuleState>, genesis_parent: &str) -> migrate_core::StagedStore`, and
  `migrate_core::StagedStore` with its public fields `objects:
  std::collections::BTreeMap<String, Vec<u8>>` and `head: String`. This module never
  reimplements any of these; it calls them.
- **`store_objects`** (`../store_objects`) supplies the module-state types this
  module seeds. It uses `store_objects::ModuleState` with public fields `prompt_blob:
  String` (serde `promptBlob`), `block_index: String` (serde `blockIndex`), `mapl:
  Option<String>`, `ir: Option<String>`, and `targets:
  std::collections::BTreeMap<String, store_objects::TargetArtifacts>`, and
  `store_objects::TargetArtifacts` with public fields `generated_tree: String` (serde
  `generatedTree`) and `attribution: Option<String>`. This module constructs
  `ModuleState` values for the seeds map; it never renames or reshapes them.
- **`store_hash`** (`../store_hash`) supplies the envelope framing, canonical JSON,
  and object naming. It uses `store_hash::ObjectKind` (the variants
  `ObjectKind::Blob`, `ObjectKind::Tree`, and `ObjectKind::BlockIndex`),
  `store_hash::canonical_json(value: &serde_json::Value) -> Vec<u8>`,
  `store_hash::envelope_bytes(kind: store_hash::ObjectKind, payload: &[u8]) ->
  Vec<u8>`, and `store_hash::object_name(kind: store_hash::ObjectKind, payload:
  &[u8]) -> String`. This module frames every component object it publishes through
  `store_hash` and never reimplements canonical JSON, envelope framing, or hashing.
- **`store_blocks`** (`../store_blocks`) supplies the prompt segmentation index. It
  uses `store_blocks::segment(prompt: &str, seg_version: u32) ->
  store_blocks::BlockIndex`, `store_blocks::block_index_object_name(index:
  &store_blocks::BlockIndex) -> String`, and the constant `store_blocks::SEG_VERSION`.
  This module segments a prompt through `store_blocks::segment` under
  `store_blocks::SEG_VERSION` and never reimplements segmentation.
- **`store_tree`** (`../store_tree`) supplies the generated-tree builder. It uses
  `store_tree::TreeFile` with public fields `path: String`, `hash: String`, and
  `mode: u32`; `store_tree::build_tree(files: &[store_tree::TreeFile]) ->
  Result<store_tree::BuiltTree, store_tree::StoreTreeError>`; `store_tree::BuiltTree`
  with public fields `root: String` and `objects: std::collections::BTreeMap<String,
  store_tree::Tree>`; `store_tree::Tree`; `store_tree::tree_object_name(tree:
  &store_tree::Tree) -> String`; and the constant `store_tree::FILE_MODE` (the decimal
  value `33188`). This module builds a generated tree through `store_tree::build_tree`
  and never reimplements tree building.
- **`store_reduce`** (`../store_reduce`) is the typed query layer over the
  content-addressed store, used only by the downstream integration test. It uses
  `store_reduce::ObjectProvider`, `store_reduce::classify(provider: &P, module: &str,
  target: &str, observed: &store_reduce::Observed) -> Result<store_reduce::Classification,
  store_reduce::ReduceError>` with the variant `store_reduce::Classification::CurrentStateOnly`,
  `store_reduce::Observed`, and `store_reduce::event_graph(provider: &P, module: &str) ->
  Result<Vec<store_reduce::EventNode>, store_reduce::ReduceError>`. The test calls these to
  prove the migrated store is consumable; this module never reimplements the reducer.
- **`store_io`** (`../store_io`) supplies the disk-backed `ObjectProvider`, used only by
  the downstream integration test. It uses `store_io::DiskProvider` and
  `store_io::DiskProvider::open(root: &std::path::Path) -> store_io::DiskProvider`, which
  reads objects and `HEAD` from a materialized store root in exactly the layout
  `materialize_staged_store` writes. The test opens a `DiskProvider` over the migration's
  `dest` and hands it to the reducer.

## Bare content hashes versus envelope object names

Two different hash schemes meet in this module, and confusing them corrupts the
store. The legacy `journal.jsonl` records a file's **bare content hash** in
`hashBefore` and `hashAfter`, and `map.json` records the same bare content hash in
each `files` entry's `hash`. Those bare hashes are the values the audit classifier
compares: `migrate_core::audit` looks up a path's current hash in the map exactly as
recorded and matches it against the journal's recorded terminal hash, and this module
never recomputes a bare content hash (recomputing one would require the `sha2` crate,
which is forbidden here). The migrated store's objects, by contrast, are named by
their full **envelope object name**: the SHA-256 of the typed, versioned,
length-prefixed envelope, obtained through `store_hash::object_name`. A generated
file therefore has two unrelated names in this migration: the bare content hash the
map records (used only by the audit) and the envelope blob object name this module
computes when it seeds that file into a tree. This module reads bare hashes from the
map for the audit and computes envelope object names through `store_hash` for the
store, and it never substitutes one for the other. Consistency between the working
tree and the map is guaranteed upstream: the dirty-tree refusal guarantees the files
on disk are the committed files the map describes, and the audit's inconsistent-after
classification is what compares the recorded terminal hash to the map's current hash,
so this module performs no additional per-file rehashing.

## Reading the legacy inputs

Expose a public enum `MigrateIoError` (deriving `Debug`, `Clone`, `PartialEq`,
`Eq`) with exactly these variants:

- `Io(String)`, carrying a human-readable message, for any filesystem read or write
  failure (a missing file, an unreadable path, a failed directory creation or file
  write) and for a relative path this module refuses to resolve because it is not
  contained by the injected root (an absolute path, or one that climbs above root
  through parent traversal). An `std::io::Error` is mapped into this variant by
  carrying its display string, so the error type stays `Clone` and `Eq`; a
  containment refusal carries a short message naming the offending path, and its
  message bytes are not pinned.
- `MalformedMap(String)`, carrying serde's message, for a `map.json` text that is not
  a JSON object carrying the shape this module reads.

Expose a public struct `ModuleView` (deriving `Debug`, `Clone`, `PartialEq`,
`Eq`) with public fields `module: String`, `prompt_path: String` (the map's
`prompts` entry key, retained verbatim as the module's prompt identifier for
provenance; in the live ledger this key is the bare module name, not a filesystem
path, so this module treats it as a label and never resolves a prompt through it,
see the prompt-source rule below), and `targets:
std::collections::BTreeMap<String, Vec<String>>` (each declared target mapped to its
list of generated file paths, both taken verbatim from the map). Expose a public
struct `MapView` (same derives) with public fields `current_hashes:
std::collections::BTreeMap<String, String>` (every `files` path mapped to its bare
content `hash`) and `modules: Vec<ModuleView>` (one per `prompts` entry, in ascending
prompt-path order).

Expose `parse_map(map_text: &str) -> Result<MapView, MigrateIoError>`. It reads only
the fields this module needs and ignores every other field of the real ledger's
`map.json`, because `map.json` is a large foreign document this module does not own
and must not reject for carrying fields it does not read. Deserialize the text into a
lenient view that requires a top-level JSON object with a `files` object (each entry
an object carrying a string `hash`) and a `prompts` object (each entry an object
carrying a string `module` and a `targets` object whose every value is an object
carrying a `files` array of strings); on any failure of that shape return
`MigrateIoError::MalformedMap` carrying serde's message. Build `current_hashes` from
the `files` object (path to its `hash`), and build `modules` from the `prompts`
object: one `ModuleView` per prompt entry, its `prompt_path` the entry's key, its
`module` the entry's `module`, and its `targets` the map of each target name to that
target's `files` list, all verbatim. Fields such as `version`, `promptHash`,
`declaredTargets`, `promptHashAtGen`, and a `files` entry's `target` and `prompts`
are present in the real map and are ignored, never a parse failure. The `prompts`
key is retained in `prompt_path` exactly as written and is never interpreted as a
path: the live ledger keys each `prompts` entry by the bare module name (so the key
equals the entry's `module`), and this module accepts that verbatim, resolving the
prompt source by module name rather than by this key.

Every relative path this module reads is map-controlled or map-derived: the map's
`prompts` keys, its `files` paths, and the `.napl` artifact paths built from module
names all flow into these readers, so a hostile or corrupt map must never be able to
steer a read outside the injected root. Expose a shared containment guard that every
reader runs before it touches the filesystem: `contained_path(root:
&std::path::Path, rel: &str) -> Result<std::path::PathBuf, MigrateIoError>`. It
refuses, returning `MigrateIoError::Io` and touching no file, any `rel` that is an
absolute path (a `rel` whose `std::path::Path` `is_absolute`, or on a rooted or
prefix component) and any `rel` that, once its `.` and `..` components are collapsed
lexically against `root`, does not stay strictly within `root`; a `rel` carrying a
`..` component that would climb to or above `root` is refused. Containment is purely
lexical: the guard normalizes the component sequence itself and never calls
`canonicalize`, never resolves symlinks, and never reads the filesystem to make its
decision, so it is deterministic and cannot be raced. This module does not defend
against a symlink that already lives inside the trusted, freshly committed tree the
migration runs over; its sole job is to stop a map-recorded relative path from
escaping root through an absolute path or a `..` climb. On success it returns the
joined, contained `PathBuf`. Ordinary nested relative paths such as
`.napl/mapl/greeting.mapl` or `.napl/src/rust/greeting.rs` are contained and pass.

Expose `read_to_string_at(root: &std::path::Path, rel: &str) -> Result<String,
MigrateIoError>`: resolve `rel` through `contained_path` first, then read that file as
text, mapping any `std::io::Error` to `MigrateIoError::Io`. Expose `read_bytes_at(root:
&std::path::Path, rel: &str) -> Result<Vec<u8>, MigrateIoError>` for the same
contained read as raw bytes. Neither hardcodes a `.napl` path; the root is always
injected, and neither ever reads a path the guard refuses.

The migration's optional artifacts (a module's mapl, ir, and attribution) may be
absent, and absence is a legitimate `None`, but an absent file and an unreadable file
are different facts and this module never conflates them. Expose `read_optional_at(root:
&std::path::Path, rel: &str) -> Result<Option<Vec<u8>>, MigrateIoError>`. It resolves
`rel` through the same containment guard, then probes existence with an error-surfacing
try-exists: a definite non-existence returns `Ok(None)`, a definite existence reads the
file and returns `Ok(Some(bytes))`, and any error while probing (a permission failure,
a symlink loop, or any other metadata error) is returned as `MigrateIoError::Io`, never
swallowed into `Ok(None)`. It never uses a bare existence check that maps a metadata
error to false, because doing so would silently treat an unreadable optional artifact
as absent and drop it from the seed. An io error is an error, not an absence.

## The prompt-source rule

A module's prompt source for seeding is addressed by module name, not by the map's
`prompts` key. The prior prompt body is snapshotted on disk at `.napl/prompts-at-gen/
<module>.md`, one file per module named by the module, and that snapshot is the exact
frontmatter-stripped body the migrated store's prompt blob is content-addressed over,
the same body-only shape a prompt document has. The migration therefore reads a
module's prompt bytes from `root` joined with `.napl/prompts-at-gen/<module>.md`
through the contained reader, never from the map's `prompts` key. The live ledger
keys each `prompts` entry by the bare module name and keeps the authored prompt source
outside `.napl`, so the key is not a readable path and the authored source is not
addressable from the map alone; the module-named body snapshot is, and it is contained
under `root`, resolvable with no directory walk and no discovery dependency. This rule
is uniform: every seeded module, including a current-state-only module, reads its
prompt body from its own `.napl/prompts-at-gen/<module>.md`, and a module whose body
snapshot is absent or unreadable surfaces the same `MigrateIoError::Io` any required
read does, never a silent skip.

## The audit command

Expose `audit_report_from(journal_text: &str, map_text: &str) -> Result<String,
MigrateIoError>`, the pure core of `napl migrate --audit`: parse the map through
`parse_map`, parse the journal through `migrate_core::parse_journal`, and audit it
through `migrate_core::audit` against the map's `current_hashes` and the map's module
inventory. The inventory is the set of module names the map declares, built from
`parse_map`'s `modules` (each `ModuleView`'s `module` name); it is exactly this set that
lets the audit surface a map-declared module with no journal history as a
current-state-only scar rather than laundering it into a clean report. Render the
report through `migrate_core::render_audit_report`, returning the exact report string.
It reads no files and touches no disk.

Expose `run_audit(root: &std::path::Path) -> Result<String, MigrateIoError>`: read
`journal.jsonl` and `map.json` from `root` (through `read_to_string_at`), then return
`audit_report_from` over those two texts. This is the whole body of the read-only
`napl migrate --audit` command; the caller prints the returned string to standard
output byte for byte. The report is the maintainer's sanction artifact and its bytes
are exactly those `migrate_core::render_audit_report` pins.

## The object layout and materialization

The migrated store's on-disk layout is design-frozen. Every object is a plain file
whose bytes are its full envelope, stored at a two-character fan-out path under an
`objects` directory, and the store's single mutable ref is a `HEAD` file holding the
head snapshot's name.

Expose `object_path(name: &str) -> String`: the object's store-relative path,
exactly `objects/`, then the first two characters of `name`, then `/`, then the
remaining characters of `name`. For a sixty-four-character object name this yields
`objects/<first two hex>/<remaining sixty-two hex>`.

Expose `materialize_staged_store(staged: &migrate_core::StagedStore, dest:
&std::path::Path) -> Result<(), MigrateIoError>`. The `dest` is the store root, a
fresh single-writer directory this migration owns (a sibling temporary directory);
this is a bulk write of a fresh store, not the concurrent publication primitive, so
no locks and no compare-and-swap are involved. Even though this is a bulk write, every file this step publishes appears atomically,
so an interrupted run never leaves a half-written object or, worst of all, a `HEAD`
that names a snapshot whose objects are not all on disk. For every `(name, envelope)`
pair in `staged.objects`, first create the two-character fan-out directory under
`dest` when it does not exist, then write `envelope` to a temporary file in that same
fan-out directory (a sidecar beside the final object path, so the rename that follows
is a same-directory rename and never crosses a filesystem boundary), then rename that
temporary file onto the final path at `dest` joined with `object_path(name)`. The
published object file therefore only ever exists with its complete envelope bytes; a
partial write lives only in the temporary sidecar and is never observable at the
object's real path. After every object has been renamed into place, and only then,
publish `HEAD` the same way: write `staged.head` followed by a single newline to a
temporary file in `dest`, then rename that temporary onto `dest` joined with `HEAD`.
`HEAD` is renamed last, after every object it could name is durably at its path, so a
reader that observes `HEAD` always finds the snapshot it names and every object that
snapshot reaches already present, and a partial `HEAD` temporary never appears as a
published ref. Every filesystem failure (a directory creation, a temporary write, or a
rename) maps to `MigrateIoError::Io`. Object files carry the exact envelope bytes
handed in, never re-encoded, and `HEAD` carries the head name and one trailing newline
and nothing else. After a successful materialize the only files under `dest` are the
object files at their fan-out paths and the single `HEAD`; no temporary sidecar
survives, because each was renamed away.

## Seeding a module-state from working files

The final migration snapshot's module-states are seeded from the current working
files, so the migrated HEAD is complete and exact even where history is not. Seeding
is pure over the bytes of those files: the caller reads each file and hands its bytes
in, so the function has no filesystem dependency and is fully deterministic.

Expose a public struct `GeneratedFile` (deriving `Debug`, `Clone`, `PartialEq`,
`Eq`) with public fields `path: String` (the generated file's tree-relative path),
`bytes: Vec<u8>` (its exact content), and `mode: u32` (its file mode). Expose a
public struct `SeededModule` (same derives) with public fields `state:
store_objects::ModuleState` (the seeded module-state value) and `objects:
std::collections::BTreeMap<String, Vec<u8>>` (every component object the state
references, keyed by object name to its envelope bytes, ready to merge into the staged
store).

Expose `seed_module_state(prompt_bytes: &[u8], mapl_bytes: Option<&[u8]>, ir_bytes:
Option<&[u8]>, target: &str, generated: &[GeneratedFile], attribution_bytes:
Option<&[u8]>) -> SeededModule`. It composes the frozen builders, never reimplementing
any of them, and assembles both the module-state and its component objects:

- The prompt blob: its envelope is `store_hash::envelope_bytes(ObjectKind::Blob,
  prompt_bytes)` and its name is `store_hash::object_name(ObjectKind::Blob,
  prompt_bytes)`. The name becomes the state's `prompt_blob`, and the object is
  inserted into `objects`. A blob's payload is raw bytes, never canonical JSON.
- The block index: segment the prompt through `store_blocks::segment(prompt,
  store_blocks::SEG_VERSION)` where `prompt` is the UTF-8 string of `prompt_bytes`,
  name it through `store_blocks::block_index_object_name`, and set that name as the
  state's `block_index`. Frame the index's own object by serializing the `BlockIndex`
  to a `serde_json::Value` and inserting `store_hash::envelope_bytes(ObjectKind::BlockIndex,
  &store_hash::canonical_json(&value))` into `objects` under that same name, which
  equals `store_blocks::block_index_object_name` over the index.
- The mapl and ir: when `mapl_bytes` is `Some`, its blob name becomes the state's
  `mapl` and its blob object is inserted; when `None`, the state's `mapl` is `None`
  and no object is added. The ir follows the identical rule with `ir_bytes` and the
  state's `ir`. Both sit at the module level, not inside a target.
- The generated tree for `target`: build one `store_tree::TreeFile` per
  `GeneratedFile`, its `path` the file's `path` verbatim, its `hash` the blob object
  name `store_hash::object_name(ObjectKind::Blob, &file.bytes)`, and its `mode` the
  file's `mode`; call `store_tree::build_tree` over that slice. The build's `root`
  becomes the target's `generated_tree`. Insert into `objects` every generated file's
  blob object (envelope over its bytes) and, for every `(name, tree)` pair in the
  build's `objects`, the tree's envelope
  `store_hash::envelope_bytes(ObjectKind::Tree, &store_hash::canonical_json(&value))`
  under `name`, where `value` is the serialized `Tree` and `name` equals
  `store_tree::tree_object_name` over that tree.
- The attribution: when `attribution_bytes` is `Some`, its blob name becomes the
  target's `attribution` and its blob object is inserted; when `None`, the target's
  `attribution` is `None`.
- Assemble the `store_objects::ModuleState` with the `prompt_blob`, `block_index`,
  `mapl`, and `ir` set above and a `targets` map holding one entry, `target` mapped to
  a `store_objects::TargetArtifacts` with the `generated_tree` and `attribution` set
  above. The module-state object itself is not inserted into `objects`; it is framed
  by `migrate_core::build_staged_store` from the seed, so `objects` carries only the
  components the state references.

## The genesis parent

Expose `pub const GENESIS_PARENT: &str =
"0000000000000000000000000000000000000000000000000000000000000000"`, the store-wide
genesis sentinel: the all-zeros object name, sixty-four `0` characters. It is
shape-valid, never published, and absent from every store by construction, so the
snapshot spine's absent-ancestor walk terminates at it with no special genesis case.
The same sentinel also stands as the `event_head` of a current-state-only module's root
entry, where it is not an absent ancestor to walk over but the module's empty-history
boundary: the store's reducer recognizes that sentinel value and answers a
current-state-only module's event chain as empty, its classification as
current-state-only, and its ordinal lookup as absent, never fetching a nonexistent event.
This is the exact value `napl migrate` passes as the final snapshot chain root's
parent; `migrate_core::build_staged_store` takes the genesis parent as a parameter and
this module supplies `GENESIS_PARENT` for it in production. It is never confused with
a creation step's absent `hashBefore`, which is a JSON `null`, not this hash string.

## The migrate command

Expose a public enum `MigrateOutcome` (deriving `Debug`, `Clone`, `PartialEq`,
`Eq`) with exactly these variants:

- `Migrated { head: String, object_count: usize }`, the head snapshot name the store
  was written to and the number of objects written.
- `RefusedDirty`, the migration refused because the working tree is dirty.
- `Aborted(Vec<String>)`, the migration aborted because the current audit is worse
  than the sanctioned baseline, carrying the offending keys in ascending byte order.

Expose `run_migrate(root: &std::path::Path, dest: &std::path::Path, dirty: bool,
sanctioned: &migrate_core::AuditResult) -> Result<MigrateOutcome, MigrateIoError>`.
The `dirty` flag and the `sanctioned` baseline are injected values, never read from a
clock or a live `git` invocation, so the whole command is deterministic and
tempdir-testable. It proceeds in this order, writing nothing to `dest` unless it
reaches the materialize step:

- Read `journal.jsonl` and `map.json` from `root`, parse the map through `parse_map`,
  parse the journal through `migrate_core::parse_journal`, and audit it through
  `migrate_core::audit` against the map's `current_hashes` and the map's module
  inventory (the set of the map's `ModuleView` module names). The same inventory the
  audit command uses, so a current-state-only module surfaces identically whether the
  maintainer runs `--audit` first or the migration audits internally.
- If `dirty` is `true`, return `Ok(MigrateOutcome::RefusedDirty)` without writing any
  file: a dirty tree is refused before anything is staged.
- Compute `migrate_core::compare_to_sanctioned(&current_audit, sanctioned)`. If it is
  `MigrateDecision::Abort(keys)`, return `Ok(MigrateOutcome::Aborted(keys))` without
  writing any file: a live ledger worse than the sanctioned report aborts.
- Otherwise seed each module. For every `ModuleView` in the map, read its prompt bytes
  from `root` joined with `.napl/prompts-at-gen/<module>.md` through `read_bytes_at`,
  where `<module>` is the `ModuleView`'s `module` name (the prompt-source rule above);
  read its mapl bytes from `root` joined with `.napl/mapl/<module>.mapl` through
  `read_optional_at` (an absent file is `None`, an unreadable file is an `Io` error);
  read its ir bytes from `root` joined with `.napl/ir/<module>.yaml` through
  `read_optional_at`; read its attribution bytes from `root` joined with
  `.napl/attribution/<module>.yaml` through `read_optional_at`. For the
  module's one target and its file list, read each generated file's bytes from `root`
  joined with that file's path and build a `GeneratedFile` whose `path` is the file
  path exactly as the map records it, whose `bytes` are the file's content, and whose
  `mode` is `store_tree::FILE_MODE`. Generated file paths are carried into the tree
  verbatim from the map, the faithful identity mapping, so the tree mirrors the
  recorded paths and no path convention is invented. Call `seed_module_state` and
  collect its `SeededModule`.
- Assemble the seeds map (module name to the seeded `store_objects::ModuleState`),
  call `migrate_core::build_staged_store(&journal, &current_audit, &seeds,
  GENESIS_PARENT)`, and merge every seeded module's component objects into the staged
  store's `objects` (a shared object name maps to identical bytes, so a merge is
  idempotent). Materialize the merged staged store into `dest` through
  `materialize_staged_store`, and return `Ok(MigrateOutcome::Migrated { head:
  staged.head.clone(), object_count: staged.objects.len() })`.

Every module the map declares is seeded, including a module whose `prompt_path` and
generated files exist on disk but whose legacy events have vanished from the journal:
the emptied-mapl current-state-only scar. This module seeds such a module exactly like
any other, from its current working files, and hands it into the seeds map. The
reachability of that seed is the builder's contract, not this shell's: `migrate_core::
build_staged_store` gives every seeded module a root entry, so a current-state-only
module reaches the migrated `HEAD` with its `event_head` pointing at the genesis-parent
sentinel `GENESIS_PARENT`, never dropped from the snapshot. This shell fabricates no
event to make that happen; it only seeds the current state and lets the builder place
it in the root.

Only the `Migrated` path writes to `dest`; the `RefusedDirty` and `Aborted` paths
leave `dest` untouched.

## Fixtures the tests pin

The sixty-four-character hash constants are each a single character repeated
sixty-four times: `A64` is `a`, `B64` is `b`, `C64` is `c`, `D64` is `d`, `F64` is
`f`, `H2_64` is the digit `2`, and `ZERO64` is the digit `0`.

The map fixture `MAP_VIEW` is a `map.json` text whose `version` is `2`, whose
`prompts` object carries one entry keyed `prompts/greeting.md` with `module`
`greeting`, a `promptHash` string, a `declaredTargets` array, and a `targets` object
with one target `rust` carrying a `promptHashAtGen` string and a `files` array
holding the one path `.napl/src/rust/greeting.rs`, and whose `files` object carries
two entries: `a.rs` with `target` `rust`, `hash` `A64`, and a `prompts` array, and
`.napl/src/rust/greeting.rs` with `target` `rust`, `hash` `B64`, and a `prompts`
array. Parsing it yields `current_hashes` mapping `a.rs` to `A64` and
`.napl/src/rust/greeting.rs` to `B64`, and one `ModuleView` for `greeting` with
`prompt_path` `prompts/greeting.md` and target `rust` mapped to the one file path.
The extra `version`, `promptHash`, `declaredTargets`, `promptHashAtGen`, and per-file
`target` and `prompts` fields are ignored, never a parse failure.

The map fixture `MAP_BAD` is the text `{"version":2}`, a JSON object with no `files`
map, which `parse_map` rejects as `MigrateIoError::MalformedMap`.

The root fixture `ROOT_CLEAN` is a temporary directory holding a `journal.jsonl` of
these two lines and a `map.json` whose `files` object gives the current hashes:

- line 1
  `{"gen":1,"module":"m","target":"rust","files":[{"path":"a.rs","hashBefore":null,"hashAfter":"A64"}]}`
- line 2
  `{"gen":2,"module":"m","target":"rust","files":[{"path":"b.rs","hashBefore":null,"hashAfter":"B64"}]}`

with the map's `files` object mapping `a.rs` to `A64` and `b.rs` to `B64` (its
`prompts` object may be empty), so `run_audit` returns exactly the pinned clean
report. The root fixture `ROOT_MIXED` is a temporary directory holding a
`journal.jsonl` of these six lines and a `map.json` whose `files` object maps `a.rs`
to `A64`, `b.rs` to `B64`, `c.rs` to `H2_64`, and `d.rs` to `F64`:

- line 1
  `{"gen":1,"module":"m","target":"rust","files":[{"path":"a.rs","hashBefore":null,"hashAfter":"A64"}]}`
- line 2
  `{"gen":2,"module":"m","target":"rust","files":[{"path":"b.rs","hashBefore":"E64","hashAfter":"B64"}]}`
- line 3
  `{"gen":3,"module":"m","target":"rust","files":[{"path":"c.rs","hashBefore":null,"hashAfter":"H1_64"}]}`
- line 4
  `{"gen":4,"module":"m","target":"rust","files":[{"path":"c.rs","hashBefore":"H9_64","hashAfter":"H2_64"}]}`
- line 5
  `{"gen":5,"module":"m","target":"rust","files":[{"path":"d.rs","hashBefore":null,"hashAfter":"D64"}]}`
- line 6 the text `{ this is not valid json`

with `E64` the letter `e`, `H1_64` the digit `1`, and `H9_64` the digit `9`, all
written out in full, so `run_audit` returns exactly the pinned anomaly report. These
two report fixtures reuse the identical journals and current-hash maps that
`migrate_core` pins for its `JRN_CLEAN` and `JRN_MIXED` cases, so their reports are
the same pinned bytes, now produced end to end from files on disk.

The name fixture `NAME_SNAP` is the object name
`8157965a4ea89aff71b226fffc08298376f1cbe6e2b113b7d3b34c5ff7a0e845`, whose
`object_path` is
`objects/81/57965a4ea89aff71b226fffc08298376f1cbe6e2b113b7d3b34c5ff7a0e845`.

The store fixture `STORE_MIN` is a `migrate_core::StagedStore` value built directly in
the test, not derived from `build_staged_store`, so its bytes are fully pinned. Its
`head` is `8157965a4ea89aff71b226fffc08298376f1cbe6e2b113b7d3b34c5ff7a0e845`. Its
`objects` map holds exactly two entries at distinct fan-out shards: the snapshot
object named
`8157965a4ea89aff71b226fffc08298376f1cbe6e2b113b7d3b34c5ff7a0e845` whose envelope
bytes are `napl-store snapshot v1 271\n` followed by the canonical snapshot payload
`{"parents":["ZERO64"],"root":{"greeting":{"eventHead":"65407002b376af4c707dbab5e9a668c743cffb1bd14ef427ca64cf49be8c4fff","moduleState":"e4351cea324d75b2362a7321008ddc4d9b98b0ea13f57650445dab61bb0aa272"}},"seq":2}`
and a trailing newline (with `ZERO64` written out as sixty-four `0` characters), and
the blob object named
`ed2f545b2702bcc01d9d013e8c0719e330c176c7729b6fe6b73c0f4310a35360` whose envelope
bytes are `napl-store blob v1 168\n` followed by the verbatim line
`{"gen":1,"module":"greeting","target":"rust","files":[{"path":"g.rs","hashBefore":null,"hashAfter":"H2_64"}]}`
with `H2_64` written out and no trailing newline. Materializing it into a temporary
`dest` writes the snapshot envelope at
`objects/81/57965a4ea89aff71b226fffc08298376f1cbe6e2b113b7d3b34c5ff7a0e845`, the blob
envelope at `objects/ed/2f545b2702bcc01d9d013e8c0719e330c176c7729b6fe6b73c0f4310a35360`,
and `HEAD` holding
`8157965a4ea89aff71b226fffc08298376f1cbe6e2b113b7d3b34c5ff7a0e845` and one newline.

The seed fixture `SEED_GREETING` calls `seed_module_state` with `prompt_bytes` the
bytes `# Greeting`, newline, newline, `Say hello to the world.`, newline (the
thirty-five-byte prompt); `mapl_bytes` the `Some` of the bytes `module: greeting`,
newline; `ir_bytes` `None`; `target` `rust`; `generated` one `GeneratedFile` with
`path` `greeting.rs`, `bytes` the bytes
`pub fn greet() -> &'static str { "hi" }`, newline, and `mode` `store_tree::FILE_MODE`;
and `attribution_bytes` the `Some` of the bytes `module: greeting`, newline,
`target: rust`, newline, `entries: []`, newline. The seeded state's `prompt_blob` is
`45b2871a9dd98a8c943d93e345cba9f284f39aec307f3d9c9530561f3ce2382f`, its `mapl` is
`Some("4b693e63b8c3b60e9c15db024bf8591e2ebb2af1da3dbe480c1c1a94ec7288ca")`, its `ir`
is `None`, and its one target `rust` carries `attribution`
`Some("f47d3959bc381f2897718c89415d753c084f8f00c1fae74576b0948a69657c5e")`. The
seeded state's `block_index` equals `store_blocks::block_index_object_name` over
`store_blocks::segment(prompt, store_blocks::SEG_VERSION)`, and the target's
`generated_tree` equals the `root` of `store_tree::build_tree` over the one
`store_tree::TreeFile` with `path` `greeting.rs`, `hash` the blob name
`e642c6c1db8a3afbd4f38967c99aa12fb18839e27fb65db9a3adfaec1d703698`, and `mode`
`store_tree::FILE_MODE`. The `SeededModule.objects` map contains the four pinned blob
names (the prompt blob `45b2871a...`, the mapl blob `4b693e63...`, the attribution
blob `f47d3959...`, and the generated file blob `e642c6c1...`), the block-index object
name, and every tree object name in the build's `objects`, and it does not contain the
module-state object itself.

The migrate fixtures are temporary roots with a `dest` directory. `MIG_DIRTY` is any
valid root (a minimal `journal.jsonl` and `map.json`) run with `dirty` `true` and any
`sanctioned` baseline, returning `MigrateOutcome::RefusedDirty` and leaving `dest`
with no `HEAD` file and no `objects` directory. `MIG_ABORT` is a root whose one
journal line
`{"gen":1,"module":"m","target":"rust","files":[{"path":"c.rs","hashBefore":null,"hashAfter":"A64"}]}`
paired with a map giving `c.rs` the current hash `B64` audits `c.rs` as
inconsistent-after, run with `dirty` `false` and a `sanctioned` baseline whose
`chains` map holds `c.rs` at `store_objects::LegacyClassification::InconsistentBefore`
and no corrupt lines, so the current inconsistent-after is worse and the outcome is
`MigrateOutcome::Aborted(["c.rs"])`, again leaving `dest` untouched. `MIG_PROCEED` is
a clean root for one module `greeting` target `rust`: a `journal.jsonl` of the one
line
`{"gen":1,"module":"greeting","target":"rust","files":[{"path":".napl/src/rust/greeting.rs","hashBefore":null,"hashAfter":"A64"}]}`,
a `map.json` in the live shape whose `prompts` object keys the bare module name
`greeting` (the key equal to the entry's `module`) to module `greeting` with target
`rust` carrying a `promptHashAtGen` string and listing the one file
`.napl/src/rust/greeting.rs`, and whose `files` object gives that path the current
hash `A64` alongside its own `target` and `prompts` fields, a prompt body file at
`.napl/prompts-at-gen/greeting.md` whose bytes are the same thirty-five-byte prompt
as `SEED_GREETING`, the generated file at `.napl/src/rust/greeting.rs`, a mapl at
`.napl/mapl/greeting.mapl`, and an attribution at `.napl/attribution/greeting.yaml`
(no ir file). The `promptHashAtGen` and per-file `prompts` fields are ignored by
`parse_map`, and the prompt body is read by module name from
`.napl/prompts-at-gen/greeting.md`, never from the `prompts` key. Run with `dirty`
`false` and a `sanctioned` baseline equal to the current audit (so the comparison
proceeds), the outcome is `MigrateOutcome::Migrated`, the written `HEAD` file holds
the outcome's `head` followed by one newline, and the store contains the seeded prompt
blob object `45b2871a9dd98a8c943d93e345cba9f284f39aec307f3d9c9530561f3ce2382f` at its
sharded path
`objects/45/b2871a9dd98a8c943d93e345cba9f284f39aec307f3d9c9530561f3ce2382f`.

The containment fixtures probe the reader guard against a temporary root holding a
readable file. `PATH_REJECT_ABSOLUTE` calls `read_bytes_at` (and, in the same test,
`read_to_string_at`) with a `rel` that is an absolute path (a real absolute path on
this platform, for instance the temporary root's own absolute path joined with a
filename, so the string genuinely begins at the filesystem root), and asserts the
result is `Err(MigrateIoError::Io(_))`, proving an absolute `rel` is refused before any
read and the message is not pinned. `PATH_REJECT_ESCAPE` calls the same readers with a
`rel` of `../escape.txt` (a parent-traversal that climbs above root) against a root
that has a sibling file one level up, and asserts the result is
`Err(MigrateIoError::Io(_))`, proving a `..` climb is refused and the sibling above
root is never read. Both assert only the `Io` variant, never the message bytes.

`MAT_NO_PARTIAL` is the same two-object `STORE_MIN` staged store materialized into a
fresh temporary `dest`. After `materialize_staged_store` returns, the test asserts the
`HEAD` file holds exactly `8157965a4ea89aff71b226fffc08298376f1cbe6e2b113b7d3b34c5ff7a0e845`
and one trailing newline, and, recursively walking `dest`, asserts the only regular
files present are the two object files at their fan-out paths
`objects/81/57965a4ea89aff71b226fffc08298376f1cbe6e2b113b7d3b34c5ff7a0e845` and
`objects/ed/2f545b2702bcc01d9d013e8c0719e330c176c7729b6fe6b73c0f4310a35360` and the
single `HEAD`, so the count of files that are neither of these two objects nor `HEAD`
is zero: no temporary sidecar and no partial ref survives the atomic materialize.

`MIG_OPT_UNREADABLE` is the clean single-module `MIG_PROCEED` root with one alteration:
the optional mapl artifact at `.napl/mapl/greeting.mapl` is not a readable file but a
symlink loop (a symlink whose target resolves back to itself), so probing its existence
raises a metadata io error rather than a clean present-or-absent answer. Run with
`dirty` `false` and the equal sanctioned baseline, `run_migrate` returns
`Err(MigrateIoError::Io(_))`, proving the unreadable optional artifact surfaces as an io
error and is never silently seeded as an absent `None`. The test asserts only the `Io`
variant, not the message bytes.

`MIG_CURRENT_ONLY` is a clean root whose one module `greeting` is current-state-only:
its `journal.jsonl` is empty (the module's legacy events are gone, the emptied-mapl
scar), yet its current working files survive. Its `map.json` is in the live shape: its
`prompts` object keys the bare module name `greeting` to module `greeting` with target
`rust` listing the one file `.napl/src/rust/greeting.rs`, and its `files` object gives
that path the current hash `A64`; the working tree carries the same thirty-five-byte
prompt as `SEED_GREETING` at `.napl/prompts-at-gen/greeting.md`, the generated file at
`.napl/src/rust/greeting.rs`, a mapl at `.napl/mapl/greeting.mapl`, and an attribution
at `.napl/attribution/greeting.yaml` (no ir file). The journal names no path chain and no corrupt line, but `greeting` is
declared in the map inventory and named by no journal entry, so the audit is NOT clean:
it surfaces `greeting` as a distinct current-state-only scar. `run_audit` over this root
returns exactly
`napl migrate audit v1\nentries 0\ncorrupt-lines 0\nchains 0\nexact 0\nmissing-prefix 0\ninconsistent-before 0\ninconsistent-after 0\nunreconstructable 0\n\ncurrent-state-only greeting\nverdict anomalies\n`,
the report carrying the distinct `current-state-only greeting` line and `verdict
anomalies`, never a clean verdict. The migration still proceeds because the scar is not a
drift the abort gate measures: run with `dirty` `false` and a `sanctioned` baseline equal
to the current audit (so the abort comparison, which ignores `current_state_only`, finds
nothing worse), the outcome is `MigrateOutcome::Migrated`. The test asserts three things,
each in the same test: first, that `run_audit` returns the pinned scar report above,
byte for byte, proving the audit surfaces the scar rather than laundering it; second,
that the outcome is `Migrated`; and third, that the module is reachable from the written
`HEAD` rather than silently dropped, by reading the `HEAD` file (the head snapshot name
and one newline), reading the snapshot object at its fan-out path under `dest/objects`,
parsing that snapshot object's envelope payload as json, and asserting its `root` object
carries a `greeting` entry whose `eventHead` equals
`0000000000000000000000000000000000000000000000000000000000000000`, the genesis-parent
sentinel, and whose `moduleState` names an object file that is present under
`dest/objects` at its own fan-out path.

`MIG_CURRENT_ONLY_DOWNSTREAM` is the identical current-state-only root as
`MIG_CURRENT_ONLY`, migrated the same way into a temporary `dest` with the `Migrated`
outcome, but its test then proves the migrated store is consumable by the real reducer
rather than only structurally present. It opens a `store_io::DiskProvider` over `dest`
and drives the downstream reducer APIs that read a root entry's event head: it calls
`store_reduce::classify(&provider, "greeting", "rust", &observed)` (where `observed` is any
`store_reduce::Observed`, since the result is decided before the working comparison) and
asserts the returned `store_reduce::Classification` is exactly
`store_reduce::Classification::CurrentStateOnly`, and it calls
`store_reduce::event_graph(&provider, "greeting")` and asserts the returned node vector is
empty. Both must return their values as `Ok`, never a
`store_reduce::ReduceError::MissingObject` over the all-zeros genesis sentinel: this is
the end-to-end proof that the genesis-sentinel event head migration writes is
consumable downstream, closing the loop the reachability-only assertion left open. This
case never substitutes for `MIG_CURRENT_ONLY`, which pins the audit and the on-disk
reachability; the two are distinct and neither discharges the other.

## Test and code discipline

The frontmatter test suite is a contract, not a sketch. Each case in it is realized
by its own dedicated test function that exercises only that case, so the number of
dedicated tests is at least the number of frontmatter cases. Never fold two or more
cases into one shared test, and a single test that loops over a table of inputs never
counts as the dedicated test any of those inputs requires: such a combined test may
exist only as an extra. Cases that differ only in their input while sharing an
expected shape are still distinct cases, each owed its own dedicated test.

Enumerate the case families by name, each owed its own dedicated verbatim test. The
map cases: the `MAP_VIEW` parse case, asserting the exact `current_hashes` entries and
the one `ModuleView`, and the `MAP_BAD` case, asserting `MigrateIoError::MalformedMap`,
each its own test, and the malformed case never discharges the parse case. The audit
cases: the `ROOT_CLEAN` end-to-end report case and the `ROOT_MIXED` end-to-end report
case, each writing its journal and map into a temporary root, calling `run_audit`, and
asserting the returned string equals its pinned literal byte for byte, each its own
test. The layout cases: the `NAME_SNAP` `object_path` case and the `STORE_MIN`
`materialize_staged_store` case, each its own test. The seed case `SEED_GREETING`, its
own test. The genesis-constant case, its own test. The migrate cases: `MIG_DIRTY`,
`MIG_ABORT`, and `MIG_PROCEED`, each its own test, and none discharges another. The
containment cases: `PATH_REJECT_ABSOLUTE` and `PATH_REJECT_ESCAPE`, each its own test
asserting the reader returns `MigrateIoError::Io`, and neither discharges the other nor
any successful-read case. The atomic-materialize case `MAT_NO_PARTIAL`, its own test
asserting the exact `HEAD` bytes and that no file beyond the two objects and `HEAD`
survives; it never weakens the leftover-file assertion into a mere existence check and
never discharges the `STORE_MIN` materialize case. The unreadable-optional case
`MIG_OPT_UNREADABLE`, its own test asserting `run_migrate` returns `MigrateIoError::Io`
rather than seeding a silent `None`. The current-state-only integration case
`MIG_CURRENT_ONLY`, its own test asserting all three of: `run_audit` over the root
returns the pinned scar report byte for byte, carrying the distinct
`current-state-only greeting` line and `verdict anomalies` and never a clean verdict; the
outcome is `MigrateOutcome::Migrated`; and the written head snapshot's `root` carries the
`greeting` entry with `eventHead` the genesis-parent sentinel and a `moduleState` object
present on disk. It never asserts only that the migration succeeded while ignoring the
audit or reachability, never asserts a clean audit, and never discharges the
`MIG_PROCEED` case. The downstream-consumability case `MIG_CURRENT_ONLY_DOWNSTREAM`, its
own test, migrates the same root, opens a `store_io::DiskProvider` over `dest`, and
asserts `store_reduce::classify` returns `Classification::CurrentStateOnly` and
`store_reduce::event_graph` returns an empty node vector, both `Ok` and never a
`MissingObject` over the genesis sentinel; it drives the real reducer over the real
materialized store and never substitutes for `MIG_CURRENT_ONLY`.

Inside a case's dedicated test, hand the code exactly the fixture that case gives,
byte for byte, and assert its pinned expectation verbatim: no shorter or more
convenient stand-in, no re-derivation of a value the case pins as a literal, and no
weakening of a pinned equality into an inequality-only or recomputed check. The
`ROOT_CLEAN` test asserts the report equals `napl migrate audit v1` then a newline,
`entries 2`, `corrupt-lines 0`, `chains 2`, `exact 2`, `missing-prefix 0`,
`inconsistent-before 0`, `inconsistent-after 0`, `unreconstructable 0`, a blank line,
and `verdict clean`, each followed by one newline. The `ROOT_MIXED` test asserts the
report equals `napl migrate audit v1`, `entries 5`, `corrupt-lines 1`, `chains 5`,
`exact 1`, `missing-prefix 1`, `inconsistent-before 1`, `inconsistent-after 1`,
`unreconstructable 1`, a blank line, then the sorted anomaly lines
`inconsistent-after d.rs`, `inconsistent-before c.rs`, `missing-prefix b.rs`,
`unreconstructable line:6`, then `verdict anomalies`, each followed by one newline.
Obtain each report from `run_audit` over a temporary root and compare to the literal;
never assert a prefix or a contains, always the full bytes.

The `object_path` test asserts the exact string
`objects/81/57965a4ea89aff71b226fffc08298376f1cbe6e2b113b7d3b34c5ff7a0e845` for the
name `8157965a4ea89aff71b226fffc08298376f1cbe6e2b113b7d3b34c5ff7a0e845`. The
`materialize_staged_store` test builds the `STORE_MIN` value with its two exact
envelope byte vectors and its head, materializes into a temporary `dest`, then reads
back and asserts three things: the file at
`objects/81/57965a4ea89aff71b226fffc08298376f1cbe6e2b113b7d3b34c5ff7a0e845` holds the
snapshot envelope `napl-store snapshot v1 271\n` followed by the canonical snapshot
payload and its trailing newline byte for byte; the file at
`objects/ed/2f545b2702bcc01d9d013e8c0719e330c176c7729b6fe6b73c0f4310a35360` holds the
blob envelope `napl-store blob v1 168\n` followed by the verbatim journal line with no
trailing newline byte for byte; and the `HEAD` file holds
`8157965a4ea89aff71b226fffc08298376f1cbe6e2b113b7d3b34c5ff7a0e845` and exactly one
trailing newline. It never asserts only that the files exist, and never weakens an
envelope equality into a length or prefix check.

The `SEED_GREETING` test calls `seed_module_state` with the exact fixture bytes and
asserts each pinned value verbatim: `state.prompt_blob` equals
`45b2871a9dd98a8c943d93e345cba9f284f39aec307f3d9c9530561f3ce2382f`, `state.mapl`
equals `Some("4b693e63b8c3b60e9c15db024bf8591e2ebb2af1da3dbe480c1c1a94ec7288ca")`,
`state.ir` equals `None`, and the target `rust`'s `attribution` equals
`Some("f47d3959bc381f2897718c89415d753c084f8f00c1fae74576b0948a69657c5e")`. It then
asserts the composition agreement, proving the frozen crates are called rather than
reimplemented: `state.block_index` equals `store_blocks::block_index_object_name`
over `store_blocks::segment` of the prompt under `store_blocks::SEG_VERSION`, and the
target's `generated_tree` equals the `root` of `store_tree::build_tree` over the one
`store_tree::TreeFile` naming the generated file's blob. Finally it asserts
`SeededModule.objects` contains the four pinned blob names, the block-index object
name, and the build's tree root name, and does not contain the module-state object.
The `ir` `None` assertion is verbatim and is never weakened into an is-some check, and
the `mapl` and `attribution` assertions carry their exact pinned digests.

The genesis-constant test asserts `GENESIS_PARENT` equals the sixty-four-character
string of the digit `0`, never a shorter or differently cased value, and never the
`None` of an absent hash.

The `MIG_DIRTY` test runs `run_migrate` with `dirty` `true` and asserts the outcome is
`MigrateOutcome::RefusedDirty` and, separately in the same test, that the `dest`
directory holds no `HEAD` file and no `objects` directory, proving nothing was
written. The `MIG_ABORT` test runs `run_migrate` with `dirty` `false` and the
`InconsistentBefore` sanctioned baseline and asserts the outcome is exactly
`MigrateOutcome::Aborted(vec!["c.rs".to_string()])`, its offending vector verbatim and
in sorted order, and that `dest` was left untouched; it never asserts only that the
outcome is an abort while ignoring its keys. The `MIG_PROCEED` test runs `run_migrate`
on the clean single-module root with `dirty` `false` and the equal sanctioned
baseline, asserts the outcome is `MigrateOutcome::Migrated`, reads the written `HEAD`
file and asserts its bytes equal the outcome's `head` followed by one newline (a
self-consistency the materialize step guarantees), and asserts the store holds the
seeded prompt blob object `45b2871a9dd98a8c943d93e345cba9f284f39aec307f3d9c9530561f3ce2382f`
at `objects/45/b2871a9dd98a8c943d93e345cba9f284f39aec307f3d9c9530561f3ce2382f`, a
concrete pinned object proving the seed reached disk.

The named-substitution prohibitions for this module's confusable tokens are strict.
Never write `promptBlob` where a case pins `blockIndex`, nor `generatedTree` where a
case pins `attribution`, nor `mapl` where a case pins `ir`, nor the reverse of any of
these; each module-state field is transcribed exactly as its case names it. Never
confuse a bare content hash (the map's `files` `hash` and the journal's `hashBefore`
and `hashAfter`, compared by the audit) with an envelope object name (the store's
object names, computed through `store_hash`); the two are different values for the
same file and are never substituted for one another. The three `MigrateOutcome`
variants are exactly `Migrated`, `RefusedDirty`, and `Aborted`, and none is written
where a case pins another. The head file is exactly the head name and one trailing
newline, never without the newline and never with two. The `object_path` fan-out is
exactly the first two characters, a slash, then the remaining characters, never a
three-character or one-character split. The `GENESIS_PARENT` sentinel is the digit `0`
sixty-four times and is never confused with the `None` of a creation step's absent
hash. The audit report's fixed header token is exactly `napl migrate audit v1` and its
verdict tokens are exactly `clean` and `anomalies`, never reworded, and the trailing
newline that ends the report is never dropped.

Every case above is realized by exactly one dedicated verbatim test; a narrower,
neighboring, or recomputed test does not discharge a case; any supplemental
table-driven or integration test is separately named and never substitutes for a
dedicated test; and the count of dedicated tests is at least the count of frontmatter
cases.

Comment rules: no line or block comments anywhere in the generated code; no doc
comment on a private item; a module `//!` summary and `///` on public items only; no
doctest code blocks in any doc comment; no em dashes in any string, comment, or doc
this module emits. Every struct that deserializes external JSON reads only the fields
this module needs and never fabricates a value the input did not carry; `map.json` is
a foreign document and its unread fields are ignored rather than rejected.
