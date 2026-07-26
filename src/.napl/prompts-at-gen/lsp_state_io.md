# The language server's read-only state shell, store-backed

This module is the language server's persistent-state seam, rewritten to read the
content-addressed NAPL store instead of the retired `journal.jsonl` and the drift
authority that once lived in `map.json`. It reads the state a hover, definition,
references, CodeLens, or diagnostic request consults, and it orchestrates the staged
pure classifier. It finds the workspace root, loads a module's attribution,
machine-layer, and IR documents, aggregates every module's attribution tagged with
its prompts, loads the blame/mechanical context for a generated file from the store,
resolves a document path into generated-file context, resolves the prompt-file
location a reverse match points to, and classifies one prompt's status against the
store's HEAD. The pure parsing, validation, resolution, and rendering live in the
generated sibling crates; this module adds the filesystem reads and the store reads
around them and the YAML-to-JSON bridge.

Every reader touches either the real filesystem or the on-disk store through its
read-only provider, so this is a **read-only I/O shell**, not a pure module: it never
writes, creates, deletes, or mutates any file, and it never mutates the store. Its
behavior is pinned end-to-end by the language server's integration suite and the
never-writes-state invariant, and its store-reading classifier is additionally pinned
by the dedicated frontmatter corpus below, which drives that classifier through an
injected in-memory object provider so the pinned cases run with no filesystem and no
real store.

## The long-running reader contract

The language server is a long-running process that reads the store continuously while
other processes commit new work into it. This module reads the store correctly under
that concurrency by construction, and the discipline is load-bearing:

- **It never holds a store lock.** Every store read this module performs goes through
  `store_io::DiskProvider`, whose two methods `object_bytes` and `head_snapshot_hash`
  are bare file reads that take no lock. Only the commit critical section takes
  `locks/HEAD.lock` (through `store_io::compare_and_set_head`), and this module never
  enters that section. A long-running reader therefore never blocks a writer's commit
  and never serializes behind one; a request that arrives mid-commit reads whatever
  HEAD durably names at the instant it reads it.
- **It observes HEAD advances coherently, with no torn read.** A writer advances HEAD
  only by the atomic rename `store_io` fixes for it: write the next hash to a temp
  file, fsync it, rename it over `HEAD`, fsync the store directory. A reader that calls
  `head_snapshot_hash` therefore reads either the whole old hash or the whole new hash,
  never a spliced value, because a rename is atomic. Once a reader has resolved a HEAD
  snapshot hash, every object it walks from that snapshot is content-addressed and
  immutable: objects are published no-replace and are named by the SHA-256 of their
  bytes, so an object never changes under a name and a concurrent commit only adds new
  objects under new names. A single request thus reads one coherent snapshot of the
  world, the one HEAD named when the request resolved its head hash, even as HEAD moves
  on. This module never caches a head hash across requests in a way that would let it
  mix objects from two snapshots; each classification resolves HEAD once through the
  reducer and answers from that one snapshot.

Cite these two guarantees, do not re-derive them: the atomic HEAD rename and the
no-replace immutable object naming are owned by `store_io` and `store_hash`, and this
module depends on them rather than reimplementing any durability or ordering.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned
by the toolchain. Leave it alone. Create this module as its own member crate in a
subdirectory named `lsp_state_io/`: `lsp_state_io/Cargo.toml` (package name
`lsp_state_io`) and `lsp_state_io/src/lib.rs`. Touch nothing outside
`lsp_state_io/`. Ensure `cargo test` passes from the workspace root before
finishing.

The protocol types come from the `tower-lsp-server` crate (version `0.23`, with its
`proposed` feature enabled), which you may add as a crates.io dependency: its
`ls_types` module provides the `Location` type the prompt-location reader produces.
For the YAML-to-JSON bridge add `serde_yaml` (version `0.9`) and `serde_json`
(version `1`) as crates.io dependencies: the machine-layer, attribution, and IR
documents are YAML on disk and their validators consume JSON. For any filesystem
round-trip tests the crate carries, you may add the `tempfile` crate as a
dev-dependency. Add no other external dependency beyond the declared sibling crates.

## Builds on other modules of this workspace

Use each declared sibling crate's public API; do not reimplement its types or logic,
and do not depend on any hand-written crate. Read each one's real public API from its
own source rather than assuming a signature here. The types and functions the
behavior below names are all provided by declared siblings; take each from its owning
crate, and look up and iterate the map, record, attribution, reverse, tree, event, and
reducer types through their own public accessors. In particular:

- **`store_reduce`** supplies the typed query layer over the store: the
  `store_reduce::ObjectProvider` read trait (methods `object_bytes(&self, hash: &str)
  -> Option<Vec<u8>>` and `head_snapshot_hash(&self) -> Option<String>`), the
  `store_reduce::Observed` struct (fields `prompt_blob: Option<String>` serde
  `promptBlob` and `generated_tree: Option<String>` serde `generatedTree`), the
  `store_reduce::Classification` enum (variants `Clean`, `NeverGenerated`,
  `PromptStale`, `Drifted`, `Unattributed`, `Reworded`, `Interrupted`, `Moved`,
  `CurrentStateOnly`), the `store_reduce::ReduceError` enum (variants
  `CorruptObject(String)`, `MissingObject(String)`, `UnsupportedForLegacy`), and the
  query functions `store_reduce::classify`, `store_reduce::file_history` (the per-path
  tree-diff history the mechanical reconstruction reads), `store_reduce::event_by_ordinal`
  (the per-ordinal event lookup that reconstruction reads for a change's timestamp and
  module), and the two queries the
  store-backed classification's upstream inputs need: `store_reduce::prompt_bytes_at_head<P:
  ObjectProvider>(provider: &P, module: &str) -> Result<Option<Vec<u8>>, ReduceError>` (the
  head prompt bytes for a module, `None` when the module is absent from HEAD, the
  module-presence signal) and `store_reduce::tree_at<P: ObjectProvider>(provider: &P, module:
  &str, target: &str) -> Result<Option<store_tree::Tree>, ReduceError>` (the head generated
  tree for a target, walked to name a drifted file). This module reads the store only through
  these queries and the provider trait; it never re-walks the object graph, never re-verifies
  an object, and never reimplements a classification or a history the reducer already computes.
- **`store_io`** supplies the on-disk provider `store_io::DiskProvider`, constructed by
  `store_io::DiskProvider::open(root: &std::path::Path)` over the store root, which
  implements `store_reduce::ObjectProvider`. This module constructs a `DiskProvider`
  over the resolved store root and hands it to the reducer queries; it calls no
  mutating `store_io` function, takes no lock, and writes nothing.
- **`store_hash`**, **`store_objects`**, **`store_tree`** supply the object kinds,
  the provenance and event types, and the generated-tree type this module needs to
  build a `store_reduce::Observed` from the working tree and to interpret the events a
  history query returns. Compute the observed prompt-blob hash as the `store_hash` blob
  name of the on-disk prompt bytes through `store_hash`'s public hashing so it is in the
  exact scheme the store uses; do not hand-roll it.
- **`snapshot_io`** supplies the committed working-tree observer
  `snapshot_io::observe_generated_tree(dir: &std::path::Path, filter:
  &snapshot_filter::SnapshotFilter) -> Result<Option<String>, String>`, which walks a
  target's on-disk generated directory and returns `Ok(Some(tree_name))` with the store
  tree-object name of that directory's contents, `Ok(None)` when the directory is absent
  or empty, or `Err(message)` on a read failure. This module computes the observed
  generated-tree name only through this seam, never by re-walking the directory or
  hand-building a `store_tree::Tree`, so its filtering, path normalization, empty-directory
  handling, and executable-bit-to-mode policy are byte-identical to the CLI's working-tree
  scan and to what the store's writer recorded. It constructs the target's generated
  directory explicitly by joining `.napl/src/{target}` onto the workspace root and hands
  `observe_generated_tree` that directory.
- **`snapshot_filter`** supplies the `SnapshotFilter` policy `observe_generated_tree`
  applies. Construct the filter exactly as the CLI status and gen shells construct it for
  the same project (from the project's lock and extensions), so the LSP observes the same
  tree the CLI does; the exact construction is owned by the CLI-side builder and is
  verified at gen time (PIN-AT-GEN). Do not invent a filter policy here.
- **`text_diff`** supplies `text_diff::unified_diff(before: &str, after: &str) -> String`,
  the exact function `schemas_journal::file_patch` delegated to when the journal recorded a
  file's per-gen patch, so reconstructing a patch as `unified_diff(old, new)` over the same
  before and after blob contents reproduces the journal patch byte for byte. The mechanical
  reconstruction below uses it and never reimplements diffing.
- **`blame_render`** supplies the store variant's `render_prompt_diff(provider, ordinal) ->
  Result<String, String>`, the single owner of a gen's prompt-diff string (R-A), which it
  reconstructs for a post-migration event and recovers verbatim from the stored journal line for
  a legacy event. The mechanical reconstruction below calls it for each history entry's prompt
  diff rather than re-deriving that string, so the LSP and the CLI blame command share one
  prompt-diff producer and stay byte-identical.
- **`paths_core`** resolves the project paths, including the store root under the
  workspace `.napl/` directory. Resolve the store root through `paths_core` rather than
  spelling the store path here, so the store location stays owned by `paths_core`.

## The `.napl/` layout this shell reads

Every path this module reads is built by joining segments onto the workspace root.
The state tree is rooted at a `.napl` directory directly under the root. The
content-addressed store is the store root `paths_core` resolves under `.napl`. A
module's attribution document is `.napl/attribution/{module}.yaml`. A module's
machine-layer document is `.napl/mapl/{module}{ext}`, where `{ext}` is one of the
machine-layer extensions in the order the extensions sibling gives them. A module's IR
document is `.napl/ir/{module}.yaml`. The derived map cache is `.napl/map.json`, a
stamped cache the installer writes; this module reads it only as a cache and never
treats it as the drift or attribution authority, which now live in the store. A
generated file's workspace-relative path is `.napl/src/{target}/{target_rel_path}`.
These path spellings are load-bearing and must be byte-exact. There is no
`journal.jsonl` read anywhere in this module: the journal is retired, and every
history and drift answer comes from the store.

## The YAML-to-JSON bridge

The attribution, machine-layer, and IR documents are stored as YAML but their
validators take JSON. Provide a private bridge that parses a raw string as a
`serde_yaml` value and converts that value to a `serde_json` value, yielding nothing
when either the YAML parse or the JSON conversion fails, so a malformed document
degrades to a skipped load rather than an error.

## The workspace root

Expose `find_workspace_root(start: &Path) -> Option<PathBuf>`: walk up the ancestor
directories of `start`, beginning at `start`'s parent (not `start` itself), and
return the first ancestor that directly contains a `.napl` directory. Return `None`
when no ancestor does. Unchanged from the pre-store shell.

## The map cache read

Expose `read_map(root: &Path) -> NaplMap`, where `NaplMap` is the map crate's map
type. Read `.napl/map.json` under `root`. When the file reads successfully, parse it
with the map crate's parser and fall back to the empty-map default when the parse
fails. When the file cannot be read at all, return the empty-map default. The server
must never fail a request over a missing or corrupt map, so this function never
returns an error. This reads the demoted derived cache the installer stamps; it is not
a drift or attribution authority and is used only for the reverse-resolution and
prompt-file lookups that consume the map's declared prompts and files.

## The attribution load

Expose `load_attribution(root: &Path, module: &str) -> Option<Attribution>`, where
`Attribution` is the attribution crate's document type. Read
`.napl/attribution/{module}.yaml` under `root`; when it cannot be read, yield `None`.
Bridge the raw YAML to JSON (yielding `None` when the bridge fails) and validate it
through the attribution crate's validator, yielding `None` when validation fails and
the validated document otherwise. Unchanged from the pre-store shell: the installed
attribution YAML survives on disk.

## The machine-layer load

Expose `load_ml(root: &Path, module: &str) -> Option<Ml>`, where `Ml` is the
machine-layer crate's document type. For each machine-layer extension the extensions
sibling provides, in order, try to read `.napl/mapl/{module}{ext}` under `root`. Skip
to the next extension only when that file cannot be read. On the first extension whose
file reads successfully, commit to it: bridge its raw YAML to JSON (yielding `None`
from the whole function when the bridge fails) and validate it through the
machine-layer crate's validator, returning the validated document or `None` when
validation fails. When no extension's file can be read, return `None`. Unchanged from
the pre-store shell.

## The IR load

Expose `load_ir(root: &Path, module: &str) -> Option<Ir>`, where `Ir` is the IR
crate's document type. Read `.napl/ir/{module}.yaml` under `root`; when it cannot be
read, yield `None`. Bridge the raw YAML to JSON (yielding `None` when the bridge
fails) and validate it through the IR crate's validator, yielding `None` when
validation fails and the validated document otherwise. Unchanged from the pre-store
shell.

## The attribution sources aggregate

Expose `load_attribution_sources(root: &Path, map: &NaplMap) -> Vec<AttributionSource>`,
where `AttributionSource` is the reverse crate's attribution-source record. List the
entries of the `.napl/attribution` directory under `root`; when that directory cannot
be listed, return an empty vector. From the readable entries, keep only those file
names whose extension is exactly `yaml`, then sort those names in ascending order.
For each name in that sorted order, derive the module by removing exactly one
trailing `.yaml` suffix from the name (a single-suffix removal that strips the final
five characters, never a repeated strip: a name ending in `.yaml.yaml` yields a
module name still ending in `.yaml`), load that module's attribution through
`load_attribution`, and skip the name when the attribution does not load. For a loaded
attribution, look up the prompt files that contribute to its module through the map
crate's per-module prompt-file lookup (keyed by the attribution's own module), and
build an `AttributionSource` carrying the attribution's module, its target, its
entries, and those prompt files. Collect these in the sorted order into the returned
vector. Unchanged from the pre-store shell.

## The mechanical load, from the store

Expose `load_mechanical(root: &Path, info: &GeneratedPathInfo) -> Option<Mechanical>`,
where `GeneratedPathInfo` is the reverse crate's generated-path-info record (carrying only
`target` and `target_rel_path`, never a module) and `Mechanical` is the context crate's
mechanical record. This is the function the store rewrite reseams: it no longer reads
`journal.jsonl` and no longer replays patches to reconstruct file content. Instead it reads
the generated file's history from the store and reconstructs the blame and prompt-diff view
from the exact stored states, by the same shell composition the CLI blame command performs
(R-D keeps the committed `blame` crate unchanged, so the reconstruction is shell composition
over committed reducer, diff, and render primitives, not a new blame-crate entry point).

Resolve the owning module first. `GeneratedPathInfo` carries no module, so read the map
through `read_map` and aggregate the attribution sources through `load_attribution_sources`
over that map, then resolve the owner with the reverse crate's `reverse_matches(sources,
info.target, info.target_rel_path, None)`; take the `module` of the first returned
`ReverseMatch`. When no source owns the path (`reverse_matches` is empty), return `None`.
This is the store analog of "the blame consumer resolves a file to its owning module,"
using the same reverse resolution the rest of this module already uses; the pre-store shell
never needed an owner because the journal's file-history was keyed by path alone, but the
store keys history per module and per target.

Construct a `store_io::DiskProvider` over the store root `paths_core` resolves under `root`.
The store's file-history query indexes the target's own tree, whose entries are
**target-relative**, so query it with the **target-relative** tree path `info.target_rel_path`,
never the workspace-relative `.napl/src/{target}/{target_rel_path}` form. Ask the store for
that path's change history with `store_reduce::file_history(provider, module, info.target,
info.target_rel_path)`, which returns the change entries head-first; when the history is
empty, return `None`. Build the generated file's **workspace-relative** path as
`.napl/src/{target}/{target_rel_path}` and read the file at that path under `root`; when it
cannot be read, yield `None`. The workspace-relative form is used only for this on-disk read.

Reconstruct the file's `Vec<blame::BlameSourceEntry>` from the store history exactly as the
CLI blame shell (`cmd_blame_io`) does, so the LSP and the CLI reconstruct one identical
mechanical view. Assemble the history oldest-first (the reverse of `file_history`'s head-first
order). For each `FileHistoryEntry`, build a truthful `BlameSourceEntry` with the committed
five-field shape (`gen`, `timestamp`, `module`, `patch`, `prompt_diff`):

- `gen` is the entry's `seq` narrowed to `i64`.
- `patch` is `text_diff::unified_diff(old_content, new_content)`, where `old_content` is the
  blob content named by the entry's `old_hash` (the empty string when `old_hash` is `None`)
  and `new_content` is the blob content named by the entry's `new_hash` (the empty string
  when `new_hash` is `None`), each blob resolved to its content through the provider and
  `store_hash` verification exactly as `cmd_blame_io` resolves them.
- `timestamp` and `module` come from `store_reduce::event_by_ordinal(provider, seq)`: the
  event committed at that ordinal supplies them verbatim, and a missing event degrades each
  to the empty string rather than failing.
- `prompt_diff` is `blame_render::render_prompt_diff(provider, seq)`, the single committed
  prompt-diff producer both shells share.

Compute the blame lines with `blame::blame_file(&history, &content)` over the reconstructed
history and the file content, unchanged, and build the prompt-diff-by-generation table by
mapping each reconstructed entry to a pair of its `gen` and its `prompt_diff`. Return a
`Mechanical` carrying the blame lines and that table. Over a current-state-only module the
store history is empty (the module's event head is the genesis sentinel), so `load_mechanical`
returns `None` and the server degrades to no mechanical context rather than crashing.

Because this reconstruction calls the identical committed primitives in the identical order
`cmd_blame_io` calls them (`store_reduce::file_history` over the target-relative path,
`text_diff::unified_diff` over the same stored blob contents, `store_reduce::event_by_ordinal`,
and `blame_render::render_prompt_diff`), the reconstructed `Mechanical` is byte-identical to
the CLI blame reconstruction by construction, so the goldens for both agree. The assembly is
factored into a private helper taking the provider, module, target, and target-relative tree
path so it is unit-testable without the filesystem, and the crate carries a dedicated test
asserting the reconstructed entries match the fixture's stored blobs and events, mirroring
`cmd_blame_io`'s assembly test.

PIN-AT-GEN. The reducer history-query and event-lookup signatures
(`store_reduce::file_history`, `store_reduce::event_by_ordinal`) and
`blame_render::render_prompt_diff` are gen-verified against the committed `store_reduce` and
the `blame_render` store variant at gen time. Do not transcribe a signature beyond what is
named here; use whichever the sibling crates expose. This function gens after the
`blame_render` store variant exists.

## The generated context resolution

Expose `resolve_generated_context(root: &Path, doc_path: &Path) -> Option<GeneratedContext>`,
where `GeneratedContext` is the context crate's generated-file context record.
Compute the document's workspace-relative path through the context crate's `rel_to`
against `root`, and recognize it as a generated file through the reverse crate's
generated-path parser, yielding `None` when it is not a generated file under the
generated-source tree. Read the map through `read_map` and aggregate the attribution
sources through `load_attribution_sources` over that map. Return a `GeneratedContext`
carrying the workspace-relative path, the parsed generated-path info, the map, and
the attribution sources. Unchanged from the pre-store shell.

## The prompt-file location

Expose `prompt_location(root: &Path, m: &ReverseMatch) -> Option<Location>`, where
`ReverseMatch` is the reverse crate's match record and `Location` is the protocol
crate's location type. Read the file at the match's prompt-file path joined onto
`root`; when it cannot be read, yield `None`. Otherwise return the location the
context crate's `prompt_location_from_text` resolves from that absolute path, the
read text, and the match. Unchanged from the pre-store shell.

## The store-backed classification

Classification no longer samples drift by hashing on-disk files and comparing them to
recorded map hashes; the store's reducer owns the classification, and this module's
job is to build the observed working state and read the reducer's verdict fail-soft.
Two functions express this, an injectable inner classifier the corpus pins and the
disk-facing outer classifier the server calls.

Expose an inner `classify_observed<P: store_reduce::ObjectProvider>(provider: &P,
module: &str, target: &str, observed: &store_reduce::Observed) ->
store_reduce::Classification`. It calls `store_reduce::classify(provider, module,
target, observed)` and returns its `Classification` on `Ok`. On any
`store_reduce::ReduceError`, whatever the variant, it returns the fail-soft default
classification (below) and never propagates the error, never panics, and never writes:
a corrupt or incomplete store degrades the language server to a quiet answer, it never
crashes a request. Because this function takes the provider as a parameter, the corpus
drives it with an in-memory provider and pins every classification and every
fail-soft degrade with no filesystem.

The fail-soft default is the classification the server treats as no diagnostics: it is
`store_reduce::Classification::Clean`, the quiet answer that raises no diagnostic, so a
store the reducer cannot read leaves the prompt undecorated rather than falsely flagged
or crashed. The default is a single named private constant used by every degrade path,
so the corpus pins one value and no degrade path invents another.

The same fail-soft default governs `classify_prompt`'s own direct reducer and observer
calls, not only `classify_observed`. `classify_prompt` calls `prompt_bytes_at_head` and
`tree_at` on the reducer directly and observes the working tree through
`snapshot_io::observe_generated_tree`; a `store_reduce::ReduceError` from either reducer
call, an `Err` from the observer, or an on-disk read failure while sampling the drifted
file all degrade the whole classification to the fail-soft default exactly as a reducer
error inside `classify_observed` does. On any such degrade `classify_prompt` returns
`Ok` of the `PromptStatus` the fail-soft default classification maps to (the undecorated
`Clean` status, which raises no squiggle), never an `Err` and never a panic. The single
`Err` `classify_prompt` ever surfaces is the classifier crate's prompt-resolution error;
every store fault, observer fault, and sampling fault along the path is folded into the
one fail-soft default so a corrupt or incomplete store leaves the prompt undecorated
rather than crashing a request.

Expose the disk-facing `classify_prompt(root: &Path, rel_path: &str, raw: &str, map:
&NaplMap) -> Result<PromptStatus, String>`, where `PromptStatus` is the classifier
crate's status value. It resolves the module and declared targets the prompt at
`rel_path` declares (through the classifier crate's store-era preparation `prepare_at_head`,
whose `PreparedAtHead` exposes `module` and `targets`, not the coexisting journal-era
`prepare`; `prepare_at_head`/`PreparedAtHead` are the store-era transitional names during the
dual window per HALT-A1b); returns the classifier's own error string unchanged as the `Err`
only when that resolution fails, the one error this module still surfaces. It constructs a `store_io::DiskProvider` over the store root
`paths_core` resolves under `root`, then classifies exactly as the CLI status classifier
does, adopting one cross-surface policy, so the editor squiggle and `napl status` agree:

1. **Module presence.** Query `prompt_bytes_at_head(provider, module)`. On a
   `store_reduce::ReduceError` degrade to the fail-soft default and return its mapped
   `Clean` status. Otherwise record whether it is `Some` (the module has state at HEAD) or
   `None` (the module is absent from HEAD) as the module-presence signal the classifier
   mapping reads; this is the same recovery the CLI classifier uses so `never generated`
   and `{target}: not generated` stay distinct.

2. **Per-target verdicts.** For each declared target, in declaration order, build a
   `store_reduce::Observed`: its `prompt_blob` is `Some` of the `store_hash` blob name of
   the prompt bytes `raw` (or `None` when the prompt file is absent), and its
   `generated_tree` is the working-tree observation
   `snapshot_io::observe_generated_tree(target_dir, &filter)` over the target's generated
   directory `.napl/src/{target}` joined onto `root`: `Ok(Some(name))` carries the tree
   name, `Ok(None)` stays `None` when the target has produced no generated tree on disk, and
   an `Err` degrades the whole classification to the fail-soft default and returns its
   mapped `Clean` status. This module never hand-builds the tree name; it uses the committed
   observer so the observed tree matches the CLI's and the store writer's exactly, including
   the executable-bit-to-mode policy. Call `classify_observed` over the provider, the module,
   the target, and that observation, recording each target's returned
   `store_reduce::Classification` alongside its target name, in order.

3. **Cross-target reporting precedence.** Scan the recorded verdicts in target order and
   resolve at the first rule that fires, the same drift-then-attribution-then-staleness
   precedence the CLI classifier pins: the first `Drifted` target, else the first
   `Unattributed` target, else the first `NeverGenerated` or `PromptStale` target in order,
   else clean. When no target fires (every verdict is `Clean`, `CurrentStateOnly`, `Moved`,
   `Interrupted`, or `Reworded`), the winning verdict is `Clean` over the first declared
   target with `None` drifted file.

4. **Drifted file sample.** When the winning verdict is `Drifted`, sample the drifted file
   for that target: obtain the target's head generated tree with `tree_at(provider, module,
   target)`, degrading to the fail-soft default and returning its mapped `Clean` status on a
   `store_reduce::ReduceError`. The paths this tree names are **target-relative** tree paths;
   for each such path, in the tree's own order, form the **workspace-relative** path
   `.napl/src/{target}/{tree_path}` and resolve it against `root`. The first path that does
   not exist on disk, or otherwise the first path whose on-disk `store_hash` blob name differs
   from the hash the head tree records for it under its target-relative key, is the sampled
   drifted file, named to `status_for` by that same **workspace-relative** path
   `.napl/src/{target}/{tree_path}`, so the LSP `Drift` file matches the `napl status`
   drift detail's path exactly. Hold it as the `Some` drift file; for every other verdict the
   drift file is `None`. A file-read I/O failure while sampling degrades to the fail-soft
   default and returns its mapped `Clean` status rather than surfacing an error, keeping the
   read-only request from ever crashing.

5. **Mapping.** Map the winning verdict to a `PromptStatus` through the classifier crate's
   `status_for(classification, module_present, target, drift_file)`, passing the
   module-presence boolean from step 1, the winning target, and the sampled drift file, and
   return it as the `Ok`. The classifier crate owns the exact detail strings and the fold of
   the new nature verdicts into `Clean`; this module supplies only the observed state, the
   module-presence signal, and the drifted-file sample.

The classification never writes and never fails to produce a status: every
`Classification`, including `CurrentStateOnly`, maps through `status_for` to a
`PromptStatus`, so a current-state-only module produces a defined `Clean` status and never
crashes the server. Any `store_reduce::ReduceError` this path surfaces degrades through
`classify_observed`'s fail-soft default, so a corrupt or incomplete store leaves the prompt
undecorated rather than crashing a request.

PIN-AT-GEN. The classifier crate's store-era preparation entry point `prepare_at_head` (the
module-and-declared-targets resolution that replaces the journal-era stage-one `prepare`,
returning `PreparedAtHead` which exposes the module and the targets slice; `prepare_at_head`
and `PreparedAtHead` are the store-era transitional names that coexist with the journal-era
`prepare`/`Prepared` during the dual window per HALT-A1b, and this module binds the store-era
ones) and the classification mapping `status_for(classification, module_present,
target, drift_file)` are gen-verified against the reseamed `lsp_classify` at gen time:
`lsp_classify` owns the `PromptStatus` shape, the exact detail strings, and the fold of the
new nature verdicts (`CurrentStateOnly`, `Moved`, `Reworded`, `Interrupted`) into `Clean`,
and this module supplies the three upstream inputs `status_for` reads (the module-presence
boolean from `prompt_bytes_at_head`, the winning target, and the drifted file sampled from
`tree_at`). Do not transcribe the `PromptStatus` variants or the detail strings here; use
whichever the reseamed `lsp_classify` exposes and let it render them. This function gens
after the `lsp_classify` store variant exists. The never writes, never panics, and
total-mapping behavior is pinned here regardless of the exact variant names.

The two pre-store observables R-E preserves are each pinned by a dedicated filesystem
round-trip test over a real `store_io::DiskProvider` under a `tempfile` root, named for
what it pins and never counted against the `classify_observed` corpus above: a module absent
from HEAD classifies `PromptStale` whose detail is exactly `never generated` (module-presence
`false`); a prompt whose declared target is absent from a present module classifies
`PromptStale` whose detail is exactly `{target}: not generated` for that target
(module-presence `true`, the target-absent `NeverGenerated` branch); and a module whose
generated file drifted classifies `Drift` whose `target` and `file` name the sampled drifted
path, where `file` is the **workspace-relative** path `.napl/src/{target}/{tree_path}` the
head-tree walk identified, byte-identical to the `napl status` drift detail's path. These
three tests prove the never-generated detail split survives, the target-absent detail
survives, and `Drift` keeps its file at the full workspace-relative path, the three contract
completions R-E ratifies. Each is a distinct dedicated test and none discharges another.

`classify_prompt`'s own fail-soft folding of its direct reducer and observer calls is pinned
by its own dedicated filesystem round-trip tests over a real `store_io::DiskProvider`, distinct
from and never discharged by the `classify_observed` degrade corpus (which drives the inner
classifier, not the disk-facing outer one): a store whose head object the outer path resolves
through `prompt_bytes_at_head`, `classify`, or `tree_at` is **missing** (a
`store_reduce::ReduceError::MissingObject`) makes `classify_prompt` return `Ok` of the
undecorated `Clean` status and no `Err`; a store whose head object is **corrupt** (a
`store_reduce::ReduceError::CorruptObject`, head bytes that do not hash to their name) makes
`classify_prompt` return `Ok` of the undecorated `Clean` status and no `Err`. Each drives
`classify_prompt` end to end (not `classify_observed`) so the fold of the direct
`prompt_bytes_at_head` and `tree_at` calls is exercised, and each asserts the never-writes
invariant. The observer seam is pinned by two further dedicated tests: one asserts
`classify_prompt` builds each target's `Observed.generated_tree` through
`snapshot_io::observe_generated_tree` over the `.napl/src/{target}` directory (an observer
`Err` degrades to the undecorated `Clean` status); one seeds a generated file with the
executable bit set and asserts the observed tree name reflects the executable mode the
committed observer records, proving the LSP inherits the CLI's executable-bit-to-mode policy
rather than a hand-rolled tree. These are distinct dedicated tests and none discharges another.

## Public surface and comments

`find_workspace_root`, `read_map`, `load_attribution`, `load_ml`, `load_ir`,
`load_attribution_sources`, `load_mechanical`, `resolve_generated_context`,
`prompt_location`, `classify_observed`, and `classify_prompt` are the public surface.
The YAML-to-JSON bridge and the fail-soft-default constant are private. Any non-ASCII
character the generated Rust needs, in runtime code or tests, is written as a Rust
`\u{...}` escape rather than as a literal character. Documentation appears only as a
`///` doc-comment on a public item; where the workspace convention earns a note, that
is the only form it takes. The generated Rust carries no crate-level or module-level
`//!` doc-comment anywhere, and zero ordinary code comments: no `//` line comments and
no `/* */` block comments anywhere, in runtime code or tests, including no `//!` header
on the file. Use no em dashes anywhere in the generated code, including inside string
literals and doc comments. The code must be self-explanatory; every other explanation
of how or why the code works is omitted rather than written as a comment.

## Fixtures the corpus pins

The frontmatter corpus pins only the store-backed inner classifier
`classify_observed`, driven through an in-memory `store_reduce::ObjectProvider` built
entirely from the real upstream functions, so no intermediate object name is
transcribed: each fixture serializes its objects through the upstream `store_objects`,
`store_tree`, `store_blocks`, and `store_hash` builders and validators, indexes them by
their real names, and the provider answers `object_bytes` from that index and
`head_snapshot_hash` from the fixture's HEAD. This is the same in-memory provider the
reducer's own corpus uses, reused here so the LSP classifier is pinned over the exact
store shapes the reducer is pinned over.

A single prose module and target run through the corpus: module `greeting`, target
`rust`, prompt bytes exactly `The greeting module.\n`, and a one-file generated tree
whose only entry is `greeting.rs`.

- **LSP_CLEAN**: HEAD is a snapshot whose root maps `greeting` to a head module-state
  and a head `gen` event with outcome `ok`. The module-state's `promptBlob` is the blob
  of `The greeting module.\n`, its `blockIndex` is that prompt's validated block index,
  and its one target `rust` carries a present `generatedTree` and a present
  `attribution`. The `matching` observation carries `promptBlob` equal to the head
  module-state's `promptBlob` and `generatedTree` equal to the target's `generatedTree`.
  The `prompt_mismatch` observation keeps the matching `generatedTree` but sets
  `promptBlob` to a different well-formed hash; the `tree_mismatch` observation keeps the
  matching `promptBlob` but sets `generatedTree` to a different well-formed hash.
- **LSP_CURRENT_ONLY**: a current-state-only store, exactly the shape migration writes
  for an emptied-mapl module. HEAD is a snapshot whose root maps `greeting` to a head
  module-state identical in shape to LSP_CLEAN's and, as its `eventHead`, the genesis
  sentinel, the all-zeros object name of sixty-four `0` characters, which is never
  published and is absent from the provider by construction. The `matching` observation
  carries the head module-state's `promptBlob` and the target's `generatedTree`.
- **LSP_MISSING_STATE**: the LSP_CLEAN provider with the head module-state object removed
  from the index, so the reducer resolving it raises `store_reduce::ReduceError::MissingObject`.
  Its one mutation from LSP_CLEAN is that absent module-state object; the observation it
  hands the classifier is the LSP_CLEAN `matching` observation unchanged.
- **LSP_CORRUPT_HEAD**: the LSP_CLEAN provider whose HEAD name maps to bytes that do not
  hash to that name, so the reducer verifying the head snapshot raises
  `store_reduce::ReduceError::CorruptObject`. Its one mutation from LSP_CLEAN is those
  corrupted head bytes; the observation it hands the classifier is the LSP_CLEAN
  `matching` observation unchanged.
- **LSP_NO_HEAD**: an in-memory provider whose `head_snapshot_hash` is `None`, so the
  reducer classifies with no HEAD. The `matching` observation is LSP_CLEAN's.

PIN-AT-GEN. The `module: absent` never-generated case realizes its condition as a module
name the head snapshot's root does not contain, exactly as the reducer's own corpus does,
and never as a target absent from a present module: it hands `classify_observed` the
LSP_CLEAN provider, that absent module name, the target `rust`, and the LSP_CLEAN
`matching` observation.

## Test and code discipline

The frontmatter test suite is a contract, not a sketch. Each case in it is realized by
its own dedicated test function that exercises only that case, so the number of
dedicated tests is at least the number of frontmatter cases. Never fold two or more
cases into one shared test, and a single test that loops over a table of inputs never
counts as the dedicated test any of those inputs requires: such a combined test may
exist only as an extra. Cases that differ only in their input while sharing a shape are
still distinct cases, each owed its own dedicated test.

Enumerate the case families by name, each owed its own dedicated verbatim test. The
classification-verdict cases over a readable store: the clean case over LSP_CLEAN with
the `matching` observation asserting `store_reduce::Classification::Clean`, the
module-absent never-generated case asserting
`store_reduce::Classification::NeverGenerated`, the prompt-stale case over the
`prompt_mismatch` observation asserting `store_reduce::Classification::PromptStale`, the
drifted case over the `tree_mismatch` observation asserting
`store_reduce::Classification::Drifted`, and the current-state-only case over
LSP_CURRENT_ONLY asserting `store_reduce::Classification::CurrentStateOnly` and never
weakened into `NeverGenerated`. The fail-soft degrade cases: the missing-object degrade
over LSP_MISSING_STATE, the corrupt-object degrade over LSP_CORRUPT_HEAD, and the
no-head degrade over LSP_NO_HEAD, each asserting the classifier returns the fail-soft
default classification rather than propagating or panicking, and each a distinct
dedicated test that never discharges another: the three degrade paths differ in the
store fault they survive and each is pinned over its own fixture.

Every case additionally asserts the never-writes invariant: the classifier is handed a
read-only in-memory provider it cannot mutate and performs no filesystem write, and the
test asserts no store or filesystem mutation occurred, so the read-only contract is
pinned alongside every verdict. A test that omits this assertion does not discharge its
case.

Inside a case's dedicated test, hand the code exactly the fixture that case names, and
assert its pinned expectation verbatim: no shorter or more convenient stand-in, no
re-derivation of a value the case pins, and no weakening of a pinned equality into an
`is_ok` acceptance. The classification cases assert the exact
`store_reduce::Classification` variant, never a mere boolean and never a neighboring
variant. The degrade cases assert the classifier returned the single named fail-soft
default and that no error escaped, never a mere `is_ok`.

The named-substitution prohibitions for this module's confusable tokens are strict.
Never assert `Clean` where a case pins `NeverGenerated`, `PromptStale` where a case pins
`Drifted`, `Drifted` where a case pins `PromptStale`, or `NeverGenerated` where a case
pins `CurrentStateOnly`; the current-state-only verdict is never collapsed into
never-generated. Never confuse `promptBlob` with `generatedTree`: the prompt-stale case
mutates only `promptBlob` and the drifted case mutates only `generatedTree`, and neither
reuses the other's mutation. Never treat a fail-soft degrade as a verdict or a verdict as
a degrade: a case that pins a `Classification` over a readable store never accepts the
fail-soft default, and a case that pins the fail-soft default over a faulted store never
accepts a computed verdict.

Closing mandate on one-to-one case fidelity. Every case in the frontmatter test suite
above is realized by exactly one dedicated test that hands the code that case's own
fixture and observation and asserts that case's own pinned expectation together with the
never-writes assertion. A test that inspects a narrower property than its case declares,
that swaps in a neighboring fixture or observation, that weakens a pinned equality into
an `is_ok`, or that reuses a sibling case's values, does not discharge the case and
leaves it untested. Supplemental tests beyond the suite, including any filesystem
round-trip integration test over a real `store_io::DiskProvider`, are named for what they
add and are never counted as, nor substituted for, any suite case's dedicated test.
