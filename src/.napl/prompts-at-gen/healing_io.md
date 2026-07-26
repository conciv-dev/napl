# Generated-file healing over the content-addressed store: detecting moves and committing them

This module is the CLI's move-healing shell. A generated file the toolchain last wrote can vanish
from its recorded path because a hand `mv`, or a rename in an editor, relocated it. Rather than
reporting a false deletion plus an unattributed new file, the toolchain heals: it finds the
untracked file that carries the moved content and records the relocation.

During the store transition this module carries two healers side by side, one per era, and the
retirement slice named at the end of this document collapses it back to one. The store-era healer
`heal_moved_files_at_head` finds the untracked file that carries the moved content and records the
relocation as a real, queryable store event, letting the installer refresh the demoted `map.json`
cache view over the new HEAD: where the pre-store healer rewrote `map.json` in place and appended a
`JournalMode::Move` journal entry, the store-era healer commits one store `move` event per
relocation and writes zero map bytes and zero journal bytes of its own, because under the store the
map is no longer authority but a snapshot-wide derived cache the commit reinstalls. The journal-era
healer `heal_moved_files`, preserved verbatim from the pre-store shell for consumers not yet
switched, still rewrites `map.json` in place, relocks the moved file, and appends a
`JournalMode::Move` journal entry per heal; it keeps serving its old callers until their switch gen
and is deleted at the retirement slice. Only the store-era healer writes zero map and zero journal
bytes; the preserved journal-era healer writes both, exactly as before.

This is an **I/O shell**, not a pure module: it walks the filesystem, reads the head generated tree
through the reducer and the object provider, hashes current contents, builds the healed generated
tree, and drives a commit through an injected transaction seam; the preserved journal-era healer
reconstructs baselines from the journal, mutates the map in place, and appends to the journal. It
declares no given/expect corpus of the pure kind; its behavior is pinned by the conformance suite
(the healing scenarios) and by the dedicated tests described below. The pure move-match decision
lives in a separate crate and is called, not reimplemented. It depends only on generated sibling
crates, never on a hand-written crate.

Error-carrying operations return `Result<T, String>` where the `String` is the bare error message.
The CLI shell that wraps this module maps that string into its own error type unchanged. A
`store_reduce::ReduceError` this module surfaces is mapped to its `Display` string on the `Err`, so
a caller that already handles the reducer's errors handles this module's without translation.

Bring in `serde_json` for parsing verified subtree payload bytes into a value the tree validator
accepts.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned by the
toolchain. Leave it alone. Create this module as its own member crate in a subdirectory named
`healing_io/`: `healing_io/Cargo.toml` (package name `healing_io`) and `healing_io/src/lib.rs`.
Touch nothing outside `healing_io/`. Ensure `cargo test` passes from the workspace root before
finishing.

## The two path spaces this module reconciles (diff-drift Q3)

Two path spaces meet in this shell, and translating between them is this module's own obligation,
confirmed by the diff-drift Q3 ruling that the tree-relative generated path is the contract
boundary of `driftdetect_replay::baseline_file_content` and that its consumer shells own the
map-path to tree-path translation.

- The **workspace-relative path** is the path space the map keyed a generated file by and the space
  the pre-store healer surfaced in its refusal message and its healed-move record, for example
  `.napl/src/rust/greet.ts` or `.napl/src/rust/src/lib.rs`. It is a slash-separated posix path
  relative to the project `root`, the space `paths_core::rel_to(root, path)` renders. The move-match
  decision, the ambiguity-refusal message, the returned `HealedMove`, and the on-disk existence and
  candidate walk all live in this space, so the observable bytes stay identical to the pre-store
  healer.
- The **tree-relative path** is the path space the head generated tree addresses a file by, a
  slash-separated path relative to the target's generated-tree root, for example `greet.ts` or
  `src/lib.rs`. It is the space `store_tree` reports, the reducer's `tree_at` names, and
  `driftdetect_replay::baseline_file_content` takes. Reading a recorded baseline, reading a
  recorded blob hash, and building the healed tree all live in this space.

Resolve the target's generated root once: the target's on-disk generated directory is the project
generated-source root joined with the target name (through `paths_core`, the store variant's
generated-root accessor verified at gen time, PIN-AT-GEN), and its workspace-relative form is
`paths_core::rel_to(root, that directory)`, for example `.napl/src/rust`. Then the two translations
are exact inverses over that prefix:

- **Workspace-relative to tree-relative**: strip the generated-root workspace prefix and the single
  following `/` from the workspace-relative path. A workspace-relative path that is not under the
  generated root has no tree-relative form and names no tracked file.
- **Tree-relative to workspace-relative**: join the generated-root workspace prefix, a single `/`,
  and the tree-relative path.

Every leaf this module reads out of a head generated tree carries a tree-relative path; the module
translates it to its workspace-relative form to key the tracked set, to test on-disk existence, and
to build the move-match inputs, and translates a matched workspace-relative destination back to its
tree-relative form to build the healed tree.

## Builds on other modules of this workspace

Use each module's public API. Do not reimplement its types or logic, and do not depend on any
hand-written crate.

- **`healing_core`** (`../healing_core`): the pure verdict. `move_verdict(old_path: &str, target:
  &str, old_hash: &str, baseline: &str, candidates: &[MoveCandidate], claimed:
  &std::collections::BTreeSet<String>) -> MoveVerdict` decides one lost file's fate. `MoveCandidate`
  has public fields `path: String`, `hash: String`, `content: String`. `MoveVerdict` is an enum with
  variants `Clean(String)` (exact-content relocation), `Drifted(String)` (moved and content-changed),
  `NoMatch`, and `Ambiguous(String)` (the exact refusal text to surface). The two `String`s in
  `Clean` and `Drifted` are the new path. This module hands `move_verdict` its inputs in the
  workspace-relative path space, so the refusal message and the destinations it returns are byte-
  identical to the pre-store healer.
- **`driftdetect_replay`** (`../driftdetect_replay`): the store baseline core.
  `baseline_file_content<P: store_reduce::ObjectProvider>(provider: &P, module: &str, target: &str,
  path: &str) -> Result<Option<String>, store_reduce::ReduceError>` reconstructs a generated path's
  last-generated baseline as the exact head-tree blob content, `None` when the head tree has no such
  path. The `path` is tree-relative. This is the store replacement for the retired journal-patch
  replay; this module never replays a patch and never reads a journal.
- **`store_reduce`** (`../store_reduce`): the store read handle and the head-tree query. It uses
  `store_reduce::ObjectProvider`, with its two methods `object_bytes(&self, hash: &str) ->
  Option<Vec<u8>>` (the full unverified envelope bytes of an object, or `None` when the provider
  does not hold it) and `head_snapshot_hash(&self) -> Option<String>`; `store_reduce::tree_at<P:
  store_reduce::ObjectProvider>(provider: &P, module: &str, target: &str) -> Result<Option<store_tree::Tree>,
  store_reduce::ReduceError>`, which resolves and validates the module's head generated tree root
  for the target, returning `Ok(None)` when HEAD is absent, when the module is absent from the head
  root, or when the head module-state has no entry for the target; and `store_reduce::ReduceError`,
  of which this module raises and reuses exactly `ReduceError::MissingObject(String)` and
  `ReduceError::CorruptObject(String)` for the subtree walk below. This module reads the head tree
  root only through `tree_at`; it never reimplements the snapshot walk, the module-state resolution,
  or the genesis-sentinel discipline `tree_at` owns.
- **`store_tree`** (`../store_tree`): the generated-tree type and its builder. It uses
  `store_tree::Tree` with its public field `entries: Vec<store_tree::TreeEntry>`;
  `store_tree::TreeEntry` with its public fields `name: String`, `kind: store_tree::EntryKind`,
  `hash: String`, and `mode: u32`; `store_tree::EntryKind` with its variants `EntryKind::File` and
  `EntryKind::Dir`; `store_tree::validate_tree(value: serde_json::Value) -> Result<store_tree::Tree,
  store_tree::StoreTreeError>`, which deserializes and validates a subtree object's payload;
  `store_tree::TreeFile` with its public fields `path: String`, `hash: String`, `mode: u32`, one
  build input; `store_tree::BuiltTree` with its public fields `root: String` (the root tree object's
  name) and `objects: std::collections::BTreeMap<String, store_tree::Tree>` (the root and every
  subtree keyed by object name); and `store_tree::build_tree(files: &[store_tree::TreeFile]) ->
  Result<store_tree::BuiltTree, store_tree::StoreTreeError>`, which builds a generated tree from a
  flat leaf list, copying each input `hash` verbatim into the entry it builds. This module builds
  the healed tree through `build_tree`; it never re-segments a path, re-hashes a blob, or hand-rolls
  a tree object.
- **`store_hash`** (`../store_hash`): the object gate and the blob naming. It uses
  `store_hash::ObjectKind` with its variants `ObjectKind::Tree` and `ObjectKind::Blob`;
  `store_hash::object_name(kind: store_hash::ObjectKind, payload: &[u8]) -> String`, so an on-disk
  file's store blob name is `store_hash::object_name(store_hash::ObjectKind::Blob, file_bytes)`; and
  `store_hash::verify_object(name: &str, bytes: &[u8]) -> Result<store_hash::VerifiedObject,
  store_hash::VerifyError>`, returning a `store_hash::VerifiedObject` with public fields `kind:
  store_hash::ObjectKind` and `payload: Vec<u8>`. This module verifies every subtree it reads through
  `verify_object` before believing a byte of it, and never reimplements the envelope framing, the
  canonical JSON, or the SHA-256 naming. It never reuses the retired `hash::content_hash` scheme.
- **`store_objects`** (`../store_objects`): `store_objects::ModuleState` and
  `store_objects::Snapshot`, the module-state and snapshot builders the dedicated tests use to
  assemble each fixture's head store, published through `store_hash` and indexed by their real names
  so the in-memory provider answers over them. The production code of this module never constructs a
  `ModuleState` or a `Snapshot`: it reads the head generated tree through `store_reduce::tree_at` and
  builds the healed tree through `store_tree::build_tree`. This dependency exists so the fixtures
  build their head stores through the upstream types rather than hand-writing object bytes.
- **`targets`** (`../targets`): `get_adapter(name: &str) -> Result<TargetAdapter, String>` resolves a
  target's adapter. `TargetAdapter` has public fields `attribution_exclude_dirs`,
  `attribution_exclude_files`, `attribution_exclude_root_files`, and `attribution_exclude_suffixes`,
  each a `Vec<String>`, which define the snapshot exclusion rules for that target.
- **`snapshot_filter`** (`../snapshot_filter`): `make_filter(exclude_dirs: &[String], exclude_files:
  &[String], exclude_root_files: &[String], exclude_suffixes: &[String]) -> SnapshotFilter` builds
  the walk filter from those four adapter lists.
- **`snapshot_io`** (`../snapshot_io`): `snapshot_contents(dir: &std::path::Path, filter:
  &SnapshotFilter) -> Result<std::collections::BTreeMap<String, String>, String>` walks a target
  directory and returns, keyed by absolute path in sorted order, the raw content of every surviving
  file. `snapshot_hashes(dir: &std::path::Path, filter: &SnapshotFilter) ->
  Result<std::collections::BTreeMap<String, String>, String>` walks the same directory and returns
  the content hash of every surviving file, keyed by absolute path in sorted order; it backs only
  the preserved journal-era healer's candidate pool.
- **`paths_core`** (`../paths_core`): `NaplPaths` carries the resolved project paths; its
  generated-source root and the target's on-disk generated root are read through it (the store
  variant's accessor names verified at gen time, PIN-AT-GEN). Its public fields `src_dir: PathBuf`
  (the generated-source root) and `journal_path: PathBuf` (the journal file) back only the preserved
  journal-era healer. `rel_to(root: &std::path::Path, path: &std::path::Path) -> String` renders a
  path relative to `root` in posix form.
- **`fsutil_io`** (`../fsutil_io`): `exists(path: &std::path::Path) -> bool` tests a path. The
  store-era healer never sets a file mode: the mode of a moved file is materialized by the commit's
  install step from the healed tree entry it carries, not by this shell. The preserved journal-era
  healer, in contrast, relocks a clean move at its new path with `set_mode(path: &std::path::Path,
  mode: u32) -> std::io::Result<()>` to the constant `READONLY_MODE`, exactly as the pre-store shell
  did.

The next five crates back only the preserved journal-era `heal_moved_files`; the store-era healer
never touches them.

- **`hash`** (`../hash`): `content_hash(content: &str) -> String` hashes the new file's current
  content for the journal entry. It backs only the journal-era healer, which records a
  `hash_before` and `hash_after` on its journal file; the store-era healer names blobs through
  `store_hash::object_name` and never reuses this scheme.
- **`schemas_journal`** (`../schemas_journal`): `JournalEntry` is one journal record, with public
  fields `gen: i64`, `timestamp: String`, `module: String`, `target: String`, `prompt_hash: String`,
  `prompt_diff: String`, `mode: JournalMode`, and `files: Vec<JournalFile>`. `JournalFile` has public
  fields `path: String`, `patch: String`, `hash_before: Option<String>`, `hash_after: String`.
  `JournalMode` is an enum with a `Move` variant. `next_gen_number(entries: &[JournalEntry]) -> i64`
  returns the gen number the next entry should carry. `driftdetect_replay::reconstruct_file_content`
  takes `&[JournalEntry]`. These types back only the journal-era healer.
- **`schemas_map`** (`../schemas_map`): `NaplMap` is the module map. Its `files` field is an ordered
  map keyed by file path whose values (`FileRecord`) have public fields `target: String`, `hash:
  String`, and `prompts: Vec<String>`. Its `prompts` field is an ordered map whose values
  (`PromptRecord`) have a `targets` ordered map whose values (`PromptTargetRecord`) have a `files:
  Vec<String>` field. Access these through the ordered map's public methods (`get`, `get_mut`,
  `remove`, `insert`, `iter`, `keys`). `NaplMap` backs only the journal-era healer, which mutates it
  in place; the store-era healer treats the map as a demoted cache and never touches `NaplMap`.
- **`state_io`** (`../state_io`): `append_journal_entry(journal_path: &std::path::Path, entry:
  &JournalEntry) -> Result<(), String>` appends one entry to the journal file. It backs only the
  journal-era healer; the store-era healer writes no journal line and commits through the injected
  transaction seam instead.
- **`schemas_ordered_map`** (`../schemas_ordered_map`): the ordered map type the journal-era healer's
  dedicated tests use to construct a `NaplMap`. It is a test-only dependency of the journal-era
  surface, used solely by those tests and not by any runtime code.

## The healed-move record and the commit inputs

    pub struct HealedMove {
        pub old_path: String,
        pub new_path: String,
        pub target: String,
        pub drifted: bool,
    }

One file the toolchain tracked at `old_path`, healed to `new_path` under `target`, both in the
workspace-relative path space. `drifted` is `true` when the content also changed (matched by line
similarity, not by an exact hash). This is the observable record, its shape unchanged from the
pre-store healer. Its four fields are byte-identical to the pre-store healer's record, so both eras
share this one `HealedMove` type: the store-era `heal_moved_files_at_head`, the store-era
`detect_moved_files`, and the preserved journal-era `heal_moved_files` all return it, and there is
no separate store-era record type.

    pub struct MoveCommit {
        pub module: String,
        pub target: String,
        pub healed_tree: store_tree::BuiltTree,
        pub context: String,
    }

One relocation's commit inputs. `module` and `target` name the domain under heal. `healed_tree` is
the post-heal generated tree for the target, built by this module from the pre-heal head tree with
the moved file's RECORDED blob hash relocated to its new tree-relative path, so the transaction
publishes those tree objects and builds a module-state whose target `generatedTree` carries the same
blob hashes at the moved paths, never the on-disk bytes. `context` is the location-heal context
string byte-pinned below. The relocation is target-scoped: the committed `move` event carries
`Event.target = Some(target)`, exactly as gen events do, and advances the module-state from the
pre-heal state (`state_before`) to the post-heal state (`state_after`), a new tree object, module-
state object, and snapshot with HEAD advanced through the transaction protocol. The clean-move and
drifted-move event shapes are identical: the healed tree records the recorded blob hashes either
way, so a file that was moved and edited stays detectably drifted at its new path after the heal (on-
disk hash versus recorded blob hash at the healed path). Healing never launders drift.

    pub struct PlannedMove {
        pub healed: HealedMove,
        pub commit: MoveCommit,
    }

One detected relocation, pairing its observable record with its commit inputs, so a caller that
commits through its own transaction critical section (the gen shell) consumes the detection alone,
and a caller that commits through the injected seam (the status shell) drives both.

## The move-commit transaction seam (healing-R1, addendum execution note)

Committing a `move` event needs the full store transaction orchestration: publishing the healed
tree objects, building a new module-state whose target `generatedTree` names the healed tree root
with the module's prior head prompt blob, block index, mapl, ir, attribution, and other targets
carried unchanged (the prompt identity does not advance), building the `move` event
(`store_objects::EventPayload::Move(MoveFields { context })` carrying the context string,
`target = Some(target)`, `state_before` the pre-heal module-state and `state_after` the post-heal
module-state), stamping it with the transaction's clock, allocating its ordinal in the HEAD critical
section, advancing HEAD by compare-and-set, writing the commit marker, and installing to HEAD, which
reinstalls the demoted `map.json` cache view. That orchestration is the gen-transaction protocol
carried by `cmd_gen_io`; this shell never re-derives it and never writes a `map.json` byte of its
own (per the addendum's map-view ruling, the installer's view-writer glue owns the reinstall over
post-move HEAD).

The transaction is injected as a seam, exactly the pattern `cmd_reconcile_io`'s `commit_reconcile`
uses: `commit_move: &dyn Fn(&MoveCommit) -> Result<u64, String>`, which commits one relocation as a
full store transaction and returns the ordinal the commit allocated. `cmd_gen_io` exposes the store
transaction as its single public commit entry `commit_event(store_root, live_tree, provider,
batch_id, engine, now, commit: &EventCommit) -> Result<u64, String>` accepting the `EventCommit`
enum, whose `Move { module, target, healed_tree, context }` variant carries exactly this module's
`MoveCommit` fields. The wrapping CLI builds this `commit_move` closure to map a `MoveCommit`'s
fields onto `cmd_gen_io::EventCommit::Move { .. }` and call `commit_event`, so the move seam
discharges against that one pinned commit signature rather than an aspirational entry; there is no
PIN-AT-GEN. The global gen lock and per-domain locking are the transaction's own concern behind this
closure. When the closure returns `Err`, return that string unchanged.

Glue note: during the store transition the wrapping CLI binds the store-era healer by its
transitional name `heal_moved_files_at_head`, building the `commit_move` closure against
`cmd_gen_io::commit_event` and calling `heal_moved_files_at_head`. The retirement slice renames the
store entry back to the canonical `heal_moved_files` and switches this one glue call site to it in
the same coordinated slice.

## Reading the head generated tree as a flat leaf list

The tracked set, each lost file's recorded blob hash, and the healed tree all need the module's head
generated tree flattened to its leaves. `store_reduce::tree_at` resolves and validates the root
tree; the subtrees below it are walked through a private read gate that mirrors the baseline core's
discipline, so no downstream step ever touches unverified bytes. Given a name that a resolved tree
named as a `Dir` entry, the gate fetches the bytes with `provider.object_bytes(name)`, a `None`
being `ReduceError::MissingObject` with that name; verifies them with `store_hash::verify_object(name,
&bytes)`, any `store_hash::VerifyError` being `ReduceError::CorruptObject` with that name; checks the
verified kind is `ObjectKind::Tree`, a mismatch being `ReduceError::CorruptObject` with that name;
and parses the verified payload into a `serde_json::Value` handed to `store_tree::validate_tree`, a
parse failure or a validator error being `ReduceError::CorruptObject` with that name. A subtree the
head tree names but the provider lacks is a loud missing-object error, and a subtree that fails
verification or validation is a loud corrupt-object error: this module never silently skips a bad
object.

Flatten a module's head tree for the target: load the root with `store_reduce::tree_at(provider,
module, target)`. When it returns `Ok(None)`, the module has no head generated tree for the target,
so it contributes no tracked files and is skipped. When it returns an error, surface it. Otherwise
walk the root tree in its own entry order, and for every `File` entry emit a leaf carrying its tree-
relative path (the slash-join of the ancestor directory components and the entry name), the entry's
`hash` verbatim (the recorded store blob name), and the entry's `mode` verbatim; for every `Dir`
entry, load and validate its subtree through the gate and descend into it, prefixing the component.
The result is the flat list of the module's head-tree leaves, each a tree-relative path paired with
its recorded blob hash and recorded mode, in the tree's own order.

## Enumerating the modules under heal (the store-era source authority)

The store retires the map as authority, so the module set is supplied by the caller from prompt
discovery, the store-era source authority, exactly as the store drift detector takes its module set
(the map is retired, and a head-modules reducer query would enumerate every module that ever had
history, the wrong semantic, since healing is about the modules that currently have prompts on
disk). Take `modules: &std::collections::BTreeMap<String, String>` mapping each declared module name
to its prompt file's project-relative path (the caller builds it from discovery). Its keys are the
modules whose head generated trees this module flattens for the target.

## `detect_moved_files(provider, root, paths, target, modules) -> Result<Vec<PlannedMove>, String>`

`detect_moved_files<P: store_reduce::ObjectProvider>(provider: &P, root: &std::path::Path, paths:
&NaplPaths, target: &str, modules: &std::collections::BTreeMap<String, String>) ->
Result<Vec<PlannedMove>, String>`. Detect every tracked file the toolchain lost to a move under
`target`, and for each build its healed tree and its commit inputs. This function commits nothing.
Keep every collection deterministic and ordered so the walk order is stable.

**1. Build the tracked set.** For each module in `modules` in its (sorted) key order, flatten its
head tree for `target` as above (skipping a module whose `tree_at` is `Ok(None)`). Record each leaf
under its workspace-relative path (the tree-relative-to-workspace translation) mapping to the leaf's
owning module, its tree-relative path, its recorded blob hash, and its recorded mode. Keep, per
module, that module's flat leaf list, so the healed tree can be rebuilt from it. The tracked set is
every recorded workspace-relative path.

**2. Find the missing tracked files.** A tracked file is missing when its workspace-relative path,
resolved against `root`, does not exist (via `fsutil_io::exists`). Collect the missing files in
sorted workspace-relative-path order. If none are missing, return an empty `Vec` immediately.

**3. Collect the untracked candidate pool for the target.** Resolve the target's adapter with
`get_adapter`; if that fails, there are no candidates and no heals, return an empty `Vec`. Form the
target directory (the generated root joined with the target name); if it does not exist, return an
empty `Vec`. Build a `SnapshotFilter` from the adapter's four `attribution_exclude_*` lists with
`make_filter`, then take `snapshot_contents` of the target directory. Walk the contents map in its
(sorted absolute-path) order; for each absolute path and content, compute its workspace-relative
path with `rel_to(root, path)`; skip it if that path is in the tracked set; otherwise it is an
untracked candidate, a `MoveCandidate` whose `path` is the workspace-relative path, whose `hash` is
`store_hash::object_name(ObjectKind::Blob, content.as_bytes())` (the store blob name of the on-disk
bytes, the same scheme the tracked leaves' recorded hashes carry), and whose `content` is that
content. Keep the candidates in sorted-absolute-path order.

**4. Decide each missing file.** Keep a claimed set of new workspace-relative paths already taken by
an earlier heal, starting empty. For each missing file `old` in order: look up its tracked entry;
its module is that entry's module, its old hash is that entry's recorded blob hash, and its old
tree-relative path is that entry's tree-relative path. Its baseline is
`baseline_file_content(provider, module, target, old_tree_path)` mapped to its `Display` string on
error, then unwrapped to the empty string when `None`. Call `move_verdict(old, target, old_hash,
baseline, &candidates, &claimed)` over the shared candidate pool:

- `Ambiguous(message)`: return `Err(message)` at once, planning nothing further. No relocation is
  planned and no commit is described.
- `Clean(new_path)`: add `new_path` to the claimed set and record this relocation, drifted false.
- `Drifted(new_path)`: add `new_path` to the claimed set and record this relocation, drifted true.
- `NoMatch`: plan nothing for this file and move on.

**5. Build each relocation's healed tree and commit inputs.** For each recorded relocation in order,
in the owning module's mutable leaf list (so successive relocations in the same module compose):
remove the leaf at the old tree-relative path and add a leaf at the new tree-relative path (the
workspace-to-tree translation of `new_path`) carrying the SAME recorded blob hash and the SAME
recorded mode the removed leaf held, never a hash recomputed from the on-disk file. Build the healed
tree from the module's updated leaf list with `store_tree::build_tree`, mapping a `StoreTreeError` to
its `Display` string on error. Build the context string as pinned below. Emit a `PlannedMove` whose
`healed` is `HealedMove { old_path: old, new_path, target, drifted }` and whose `commit` is
`MoveCommit { module, target, healed_tree, context }`.

Return the planned relocations in the order the missing files were decided.

## `heal_moved_files_at_head(provider, root, paths, target, modules, commit_move) -> Result<Vec<HealedMove>, String>`

`heal_moved_files_at_head<P: store_reduce::ObjectProvider>(provider: &P, root: &std::path::Path, paths:
&NaplPaths, target: &str, modules: &std::collections::BTreeMap<String, String>, commit_move: &dyn
Fn(&MoveCommit) -> Result<u64, String>) -> Result<Vec<HealedMove>, String>`. Heal every tracked file
the toolchain lost to a move under `target`, committing each relocation as one store `move` event
through the injected seam. Return the heals applied, empty when nothing moved.

Detection and commit have different atomicity, and this function keeps them distinct. Detection is
atomic: `detect_moved_files(provider, root, paths, target, modules)` plans every relocation or none,
and an ambiguity refusal or a store or build error is propagated unchanged before a single commit is
driven, so a heal that cannot be planned cleanly mutates no store state at all. The commit phase is
not one atomic transaction across relocations: each planned relocation is committed as its own
independent, HEAD-advancing store transaction. Call `detect_moved_files`; propagate its `Err`
unchanged, committing nothing. Then, for each `PlannedMove` in order, call
`commit_move(&planned.commit)`, and on success collect `planned.healed`. When a later
`commit_move` returns `Err`, propagate that string unchanged at once; the relocations already
committed by the earlier successful `commit_move` calls stay committed and are not rolled back, so a
mid-sequence commit failure leaves a prefix of the planned heals landed and surfaces the error rather
than pretending the whole batch was atomic. When detection planned nothing, no commit is driven and
the result is an empty `Vec`.

## The location-heal context string (healing-R3)

The `MoveFields.context` string is the pre-store heal's human-readable context carried verbatim: the
exact bytes the live healer wrote as the move journal entry's file patch. For each relocation, build
the context as

    moved {old_path} -> {new_path}

where `{old_path}` and `{new_path}` are the relocation's workspace-relative old and new paths and the
arrow is the two ASCII bytes `->` surrounded by single spaces. This is the same string the retired
healer produced for its `JournalFile.patch`, transcribed byte for byte, so a consumer reading the
committed `move` event's context through the reducer's `move_records` sees the same location-heal
text the journal line carried. No new format is invented.

## The preserved journal-era healer: `heal_moved_files(root, paths, map, journal, now) -> Result<Vec<HealedMove>, String>`

During the store transition this crate also exposes the pre-store move-healing shell unchanged, so a
consumer not yet switched to the store path keeps healing moves by rewriting `map.json` and appending
to the journal. It returns the same shared `HealedMove` record. It is retained verbatim from the
pre-store shell and is deleted at the retirement slice; it keeps serving its old callers until their
switch gen.

`heal_moved_files(root: &std::path::Path, paths: &NaplPaths, map: &mut NaplMap, journal:
&[schemas_journal::JournalEntry], now: &dyn Fn() -> String) -> Result<Vec<HealedMove>, String>`. Heal
every tracked file the map lost to a move, mutating `map` in place and appending one `move` journal
entry per heal. Return the heals applied, empty when nothing moved. The caller persists the mutated
map. `now` is the timestamp source, invoked once per journaled entry.

Proceed in these stages, and keep every collection deterministic and ordered as described so the walk
order is stable.

**1. Find the missing tracked files.** The tracked set is every key of the map's `files`, in sorted
order. A tracked file is missing when its path, resolved against `root`, does not exist (via
`fsutil_io::exists`). Collect the missing files in sorted order. If none are missing, return an empty
`Vec` immediately: no map mutation, no journal write.

**2. Collect the untracked candidate pool per target.** The target set is the `target` of every
tracked file record, in sorted order. For each target in order: resolve its adapter with
`get_adapter`; if that fails, skip the target. Form the target directory by joining `paths.src_dir`
with the target name; if it does not exist, skip the target. Build a `SnapshotFilter` from the
adapter's four `attribution_exclude_*` lists with `make_filter`, then take `snapshot_hashes` and
`snapshot_contents` of the target directory. Walk the hash map in order; for each absolute path and
hash, compute its path relative to `root` with `rel_to`; skip it if that relative path is in the
tracked set; otherwise it is an untracked candidate, a `MoveCandidate` whose `path` is the relative
path, `hash` is the hash, and `content` is the matching entry from the contents map (the empty string
when absent). Keep the candidates for each target in hash-map (sorted absolute path) order.

**3. Decide each missing file.** Keep a claimed set of new paths already taken by an earlier heal,
starting empty. For each missing file `old` in order: look up its file record in the map's `files`;
skip it if absent. Its target is the record's `target` and its old hash is the record's `hash`. Its
baseline is `reconstruct_file_content(journal, old)`, or the empty string when that is `None`. Its
candidate pool is the untracked candidates collected for its target (an empty pool when the target had
none). Call `move_verdict(old, target, old_hash, baseline, &candidates, &claimed)`:

- `Ambiguous(message)`: return `Err(message)` at once. Do not mutate the map and do not write any
  journal entry.
- `Clean(new_path)`: add `new_path` to the claimed set and record a `HealedMove` with this `old`,
  this `new_path`, this target, and `drifted` false.
- `Drifted(new_path)`: add `new_path` to the claimed set and record a `HealedMove` with this `old`,
  this `new_path`, this target, and `drifted` true.
- `NoMatch`: record nothing and move on.

If no heals were recorded, return an empty `Vec`.

**4. Apply each heal to the map and the journal.** Start the gen counter at `next_gen_number(journal)`.
For each recorded heal in order:

- Before mutating the map, read the heal's old file record (by its `old_path`): its module is that
  record's first prompt when it has one, otherwise the heal's `new_path`; its hash-before is that
  record's `hash` as `Some`, or `None` when the record is gone.
- Read the new file's current content from disk (join `root` with `new_path`), propagating any I/O
  error as its display string, and hash it with `content_hash` for the hash-after.
- Rewrite the map: remove the file record stored under `old_path` and, when it existed, reinsert it
  under `new_path`; then, in every prompt's every target record, replace any `files` entry equal to
  `old_path` with `new_path`.
- If the heal is not drifted, set the new file's mode to `READONLY_MODE` with `set_mode`, propagating
  any I/O error as its display string.
- Build a `JournalEntry`: `gen` is the current counter; `timestamp` is `now()`; `module` and `target`
  as above; `prompt_hash` and `prompt_diff` are empty; `mode` is `JournalMode::Move`; `files` is a
  single `JournalFile` whose `path` is `new_path`, whose `patch` is the exact string
  `moved {old_path} -> {new_path}`, whose `hash_before` is the hash-before, and whose `hash_after` is
  the hash-after.
- Append the entry to `paths.journal_path` with `append_journal_entry`, propagating any error, then
  increment the gen counter.

Return the recorded heals. This journal-era healer's behavior must match the pre-store hand-written
`healing.rs` byte for byte: same walk order, same journal entry bytes, same error text. The
`moved {old_path} -> {new_path}` patch string is the same one the store-era healer carries as its
`MoveFields.context`, so both eras emit identical location-heal text.

## Test and code discipline

The crate carries dedicated tests over an in-memory `store_reduce::ObjectProvider` built entirely
from the real upstream `store_objects`, `store_tree`, and `store_hash` builders (the reducer's own
in-memory provider pattern, so no object name is transcribed) plus a `tempfile` root holding the on-
disk generated files, and a recording `commit_move` closure that captures every `MoveCommit` it is
handed and returns a fixed ordinal. Each fixture publishes the file blobs, builds the generated tree
over them with `store_tree` and publishes the tree and every subtree, builds a
`store_objects::ModuleState` naming that tree for the target, publishes it, builds a
`store_objects::Snapshot` whose root entry names that module-state and an event head, publishes it,
and sets HEAD to the snapshot's name. The only byte-pinned literals are the generated file contents
each fixture chooses and the context strings the tests assert; every blob and tree hash a fixture or
an assertion needs is computed from those bytes through the same upstream `store_hash` and
`store_tree` functions the code uses, never written by hand. Module `greeting`, target `rust`, and
the generated root `.napl/src/rust` run through the corpus.

Enumerate the case families by name, each owed its own dedicated test that builds that case's own
fixture, hands the code that case's own inputs, and asserts that case's own pinned outcome, neither
narrower nor recomputed. No case discharges another, and no pinned equality is weakened into an
`is_ok`, an `is_some`, or a length-only check.

- **HM_CLEAN**: the head tree names the flat file `greet.ts` at a recorded blob; on disk that path
  is missing and an untracked `greetings/greet.ts` holds byte-identical content whose store blob
  name equals the recorded hash. `move_verdict` returns `Clean`. `heal_moved_files_at_head` returns one
  `HealedMove` with `old_path` `.napl/src/rust/greet.ts`, `new_path`
  `.napl/src/rust/greetings/greet.ts`, `target` `rust`, and `drifted` false, and drives `commit_move`
  exactly once. The captured `MoveCommit` has `module` `greeting`, `target` `rust`, and `context`
  the verbatim `moved .napl/src/rust/greet.ts -> .napl/src/rust/greetings/greet.ts`; its
  `healed_tree` names a `File` leaf at tree-relative `greetings/greet.ts` whose `hash` equals the
  head-recorded blob hash (obtained from the same `store_hash` builder over the same bytes, never
  transcribed) and no longer names `greet.ts`.
- **HM_DRIFTED**: the head tree names `greet.ts` at a recorded blob; on disk that path is missing and
  an untracked `moved/greet.ts` holds content that is line-similar (at least fifty percent) to the
  recorded baseline but whose store blob name differs from the recorded hash. `move_verdict` returns
  `Drifted`. The returned `HealedMove` carries `new_path` `.napl/src/rust/moved/greet.ts` and
  `drifted` true, and the captured `MoveCommit`'s `context` is the verbatim `moved
  .napl/src/rust/greet.ts -> .napl/src/rust/moved/greet.ts`. The healed tree's `File` leaf at tree-
  relative `moved/greet.ts` carries the RECORDED (pre-heal) blob hash, asserted to equal the head-
  recorded hash and asserted NOT to equal the on-disk file's store blob name: the drifted content is
  never laundered into the healed tree.
- **HM_AMBIGUOUS**: the head tree names `greet.ts`; on disk that path is missing and two untracked
  files `one/greet.ts` and `two/greet.ts` hold byte-identical content whose store blob name equals
  the recorded hash. `move_verdict` returns `Ambiguous`, and `heal_moved_files_at_head` returns `Err` with
  that exact refusal message (the message healing_core pins, over the workspace-relative paths), and
  the recording `commit_move` closure captures nothing: no relocation is committed.
- **HM_NOTHING_MISSING**: every tracked head-tree leaf exists on disk. `heal_moved_files_at_head` returns an
  empty `Vec` and `commit_move` is never called.
- **HM_NO_MATCH**: the head tree names `greet.ts`; on disk that path is missing and the one untracked
  file neither hash-matches nor is line-similar to the recorded baseline. `move_verdict` returns
  `NoMatch`, `heal_moved_files_at_head` returns an empty `Vec`, and `commit_move` is never called.
- **HM_NESTED**: the head tree names the nested file `src/lib.rs`; on disk that path is missing and
  an untracked `moved/lib.rs` holds byte-identical content. The move heals across the two path
  spaces: the `HealedMove` carries `old_path` `.napl/src/rust/src/lib.rs` and `new_path`
  `.napl/src/rust/moved/lib.rs`, the `context` is the verbatim `moved .napl/src/rust/src/lib.rs ->
  .napl/src/rust/moved/lib.rs`, and the healed tree rebuilds the relocated nested structure, naming
  a `File` leaf at tree-relative `moved/lib.rs` at the recorded blob hash and no longer naming
  `src/lib.rs`. This test pins the workspace-to-tree and tree-to-workspace translations.
- **HM_MODULE_ABSENT**: a module in `modules` whose head root has no generated tree for the target
  (its `tree_at` is `Ok(None)`) contributes no tracked files; a lone such module yields no heal and
  never calls `commit_move`.
- **HM_CURRENT_ONLY**: a current-state-only module whose root entry's event head is the genesis
  sentinel, its head module-state seeded from the surviving working files exactly as migration
  writes it, heals a moved file from its head generated tree exactly as a historied module does: the
  recorded baseline and the recorded blob hash are read from the head tree independent of the event
  head, so a clean move commits with a healed tree carrying the recorded hash, proving the heal is
  head-anchored and never event-anchored.
- **HM_TWO_MODULES**: `modules` carries two modules, each with a clean move of one file under the
  target. `heal_moved_files_at_head` drives `commit_move` twice and returns the two `HealedMove`s in the
  module-key order the tracked set walked, each captured `MoveCommit` naming its own module and
  carrying its own healed tree and context.

Every context string asserted is the exact literal including its single-space `->` arrow, never a
prefix and never a recomputed value. Every asserted tree leaf hash is obtained from the same upstream
`store_hash` builder over the same bytes the fixture published, so the corpus is fixture-derived and
no intermediate object name is transcribed. Supplemental tests beyond the suite are named for what
they add and are never counted as, nor substituted for, any case's dedicated test.

The preserved journal-era healer carries its own dedicated tests, distinct from every store case
above, over an in-memory `NaplMap` built through `schemas_ordered_map` and a `tempfile` project root
holding the on-disk files, exactly as the pre-store shell was tested. Each is owed its own dedicated
test that builds its own map, journal, and on-disk fixture, calls `heal_moved_files`, and asserts its
pinned outcome verbatim, neither narrower nor recomputed; no journal-era case discharges another nor
any store case, and no pinned equality is weakened into an `is_ok`, an `is_some`, or a length-only
check:

- a nothing-missing case: every tracked file exists on disk, `heal_moved_files` returns an empty
  `Vec`, and no journal file is written.
- a clean-move case: the map tracks a file missing on disk whose byte-identical content sits at an
  untracked path, `heal_moved_files` returns one `HealedMove` with `drifted` false, rewrites the map
  to the new path and repoints the owning prompt's file list, relocks the moved file to
  `READONLY_MODE`, and appends one `JournalMode::Move` entry whose single `JournalFile.patch` is the
  exact `moved {old_path} -> {new_path}` string over the workspace-relative paths.
- a drifted-move case: the untracked file is line-similar but not byte-identical to the reconstructed
  baseline, `heal_moved_files` returns one `HealedMove` with `drifted` true, leaves the moved file
  writable, and journals a `hash_after` that differs from the `hash_before`.
- an ambiguous-move case: two untracked files carry identical content, `heal_moved_files` returns
  `Err` with the exact refusal text `healing_core` pins over the workspace-relative paths, and
  mutates neither the map nor the journal.
- a no-match case: no untracked file matches, `heal_moved_files` returns an empty `Vec` and writes no
  journal.
- a two-moves case: two missing files heal to two distinct untracked candidates, `heal_moved_files`
  returns two `HealedMove`s in sorted old-path order and numbers the two journal entries' `gen` in
  order from `next_gen_number`.

These journal-era tests assert the exact journal bytes, the exact map state, and the exact refusal
text, matching the pre-store hand-written `healing.rs` behavior byte for byte.

Write no explanatory line or block comments in the generated code, and no doc comment on any private
item. The crate keeps its module-level `//!` summary. Every public function carries a `///` doc
comment restating its contract, and every public struct carries a `///` doc comment. The private
helper functions and private constants of this module carry no doc comment. Beyond the module summary
and these public-item doc comments the code carries no commentary of any kind, and no doc comment
contains a doctest code block. Use no em dashes anywhere in the generated code, including inside
string literals and doc comments.

## Retirement of the journal-era healer (post-C4 retirement slice, rename plus delete)

At the store-transition retirement slice, after the C4 activation and before regen-all, this module
collapses back to one healer. Delete the preserved journal-era `heal_moved_files` and its dedicated
journal-era tests; drop the journal-era-only dependencies from the frontmatter `deps` (`hash`,
`schemas_journal`, `schemas_map`, `state_io`, `schemas_ordered_map`), remove their `Builds on`
bullets, and remove the journal-era clauses added to the `snapshot_io`, `paths_core`, and `fsutil_io`
bullets; remove the preserved-journal-era section, its dedicated-test paragraph, and the dual-era
framing from the intro. Rename the store-era `heal_moved_files_at_head` back to the canonical
`heal_moved_files` everywhere in this prompt: its section header, its signature, and every HM_ case
reference. The shared `HealedMove` type is not deleted and no separate store-era record type exists,
so nothing is removed from the record definition. In the same coordinated slice the wrapping CLI glue
call site switches from `heal_moved_files_at_head` to the canonical `heal_moved_files`; that glue edit
lands with this slice even though the glue is outside the gen gate. Regen-all must not run while the
journal-era surface or the transitional name is still present in this prompt.
