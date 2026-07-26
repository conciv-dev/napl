# Generation-time drift detection over the content-addressed store

This module is the store-backed variant of the CLI's generation-drift detector: for a
target it reports every attributed generated file that has drifted (been edited or
deleted) from what the prompt last generated. It replaces the map-and-journal detector:
where the old module walked `map.prompts` and replayed journal patches to reconstruct
each file's baseline, this variant enumerates work from a caller-supplied module set (the
store-era discovery authority, the map retired) and reconstructs each file's baseline as
the exact head-recorded blob content through the store reducer. It reads generated files
off disk to compare them, so it is an **I/O shell**, not a pure module: it declares no
given/expect corpus of the pure kind. Its behavior is pinned by the conformance suite
(the drift scenarios) and the report formatting lives elsewhere (`drift` and
`reconcile_derive`).

The function returns `Result<T, String>` where the `String` is the bare I/O or store
error message; the CLI shell that wraps this module maps that string into its own error
type unchanged.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned by the
toolchain, leave it alone. Create this module as its own member crate in a subdirectory
named `driftdetect_io/`: `driftdetect_io/Cargo.toml` (package name `driftdetect_io`) and
`driftdetect_io/src/lib.rs`. Touch nothing outside `driftdetect_io/`. Ensure `cargo test`
passes from the workspace root before finishing. Add no external dependencies.

## Builds on other modules of this workspace

Use each module's public API, do not reimplement its types or logic, and do not depend on
any hand-written crate.

- **`drift`** (`../drift`): the drift report types, unchanged. `DriftedFile` has public
  fields `file: String`, `reason: DriftReason`, `expected_hash: Option<String>`,
  `actual_hash: Option<String>`, `baseline: Option<String>`, `current: Option<String>`,
  `diff: Option<String>`. `DriftReason` is an enum with variants `Edited` and `Missing`.
  `ModuleDrift` has public fields `module: String`, `prompt_file: String`, `target:
  String`, `files: Vec<DriftedFile>`. Construct these directly; this module does not
  reshape them.
- **`driftdetect_replay`** (`../driftdetect_replay`): the store baseline core.
  `baseline_file_content<P: store_reduce::ObjectProvider>(provider: &P, module: &str,
  target: &str, path: &str) -> Result<Option<String>, store_reduce::ReduceError>`
  reconstructs a generated path's last-generated baseline as the exact head-tree blob
  content (`None` when the head tree has no such path). This is the store replacement for
  the retired journal-patch replay; this module never replays a patch.
- **`store_reduce`** (`../store_reduce`): the derived-view reducer. It uses the read trait
  `store_reduce::ObjectProvider`; `store_reduce::tree_at<P: ObjectProvider>(provider: &P,
  module: &str, target: &str) -> Result<Option<store_tree::Tree>, ReduceError>`, the head
  generated tree for a target (`Ok(None)` when the module or target is absent at HEAD);
  and `store_reduce::ReduceError`, mapped to its `Display` string on the `Err`. This module
  reads the head baseline through the reducer, never a map.
- **`store_tree`** (`../store_tree`): the generated-tree type. It uses `store_tree::Tree`
  and the tree's public entry accessors to walk, in the tree's own order, every generated
  file path the head tree names and the blob hash it records for each. This module never
  re-segments or re-hashes a tree; it reads the reducer's validated tree.
- **`store_hash`** (`../store_hash`): the object naming. It uses `store_hash::ObjectKind`
  (the variant `ObjectKind::Blob`) and `store_hash::object_name(kind: store_hash::ObjectKind,
  payload: &[u8]) -> String`. An on-disk file's store blob name is
  `store_hash::object_name(store_hash::ObjectKind::Blob, file_bytes)`; this module never
  hand-rolls a SHA-256 and never reuses the retired `hash::content_hash` scheme.
- **`store_io`** (`../store_io`): `store_io::DiskProvider::open(root: &Path) -> DiskProvider`
  opens the read provider implementing `store_reduce::ObjectProvider`; the caller constructs
  it and hands it in, or the wrapping closure does.
- **`store_objects`** (`../store_objects`): `store_objects::ModuleState` and
  `store_objects::Snapshot`, the module-state and snapshot builders the test fixtures use to
  assemble a head store, published through `store_hash` and indexed by their real names so the
  in-memory provider answers over them. The production code of this module never constructs a
  `ModuleState` or a `Snapshot`; it reads the head generated tree only through
  `store_reduce::tree_at` and `driftdetect_replay::baseline_file_content`. This dependency exists so
  the fixtures build their head stores through the upstream types rather than hand-writing object
  bytes.
- **`text_diff`** (`../text_diff`): `text_diff::unified_diff(before: &str, after: &str) ->
  String` renders the drift diff between the baseline and the current content, the exact
  function the pre-store detector used, so an edited file's diff is byte-identical.
- **`paths_core`** (`../paths_core`): resolves the target's on-disk generated root and
  renders a path relative to `root` in posix form, so a head-tree path is resolved to its
  on-disk generated file and rendered as the workspace-root-relative path the drift report
  prints. The store-root and generated-root accessors are verified at gen time (PIN-AT-GEN).

## The enumeration source (DD-R1)

The store retires the map as authority, so the module set is supplied by the caller from
prompt discovery, the store-era source authority. The detector never enumerates modules
from a reducer query: a head-modules query would list every module that ever had history,
which is the wrong semantic, since drift is about the modules that currently have prompts
on disk. The caller discovers the prompt files and builds the module-to-prompt-file map;
this module walks that map.

Expose `detect_gen_drift<P: store_reduce::ObjectProvider>(provider: &P, root:
&std::path::Path, target: &str, modules: &std::collections::BTreeMap<String, String>) ->
Result<Vec<drift::ModuleDrift>, String>`, where `modules` maps each declared module name to its
prompt file's project-relative path (the caller builds it from discovery, e.g.
`discovery_core::module_paths_from` over the discovered prompt files). This function walks exactly
the module map it is handed and owns no scope filtering of its own.

The injected `detect_drift: Fn(&str, Option<&str>) -> Result<Vec<drift::ModuleDrift>, String>` seam
`cmd_reconcile_io` consumes is a thin glue adaptation over `detect_gen_drift`: the wrapping CLI
closes over `provider`, `root`, and the discovery-supplied `modules` map, and given a target and an
optional module scope it selects the map to detect over (the full discovery map when the scope is
`None`, the single-entry submap `{scope: path}` when the scope is `Some` and the module is present,
an empty map when the scoped module is absent) and calls `detect_gen_drift(provider, root, target,
&map)`. The seam shape `(target, module_scope)` is thus fixed here as the adapter contract, with no
PIN-AT-GEN: `detect_gen_drift` stays four-argument and scope-agnostic, and the adapter applies the
scope by choosing the module map.

Walk `modules` in its (sorted) key order; for each module and its prompt file:

- Resolve the module's head generated tree for `target` with `tree_at(provider, module,
  target)`. `Ok(None)` means the module or target has no generated tree at HEAD: skip the
  module, it has nothing to drift against. A `store_reduce::ReduceError` is returned as its
  `Display` string. `Ok(Some(tree))` proceeds.
- Classify each generated path the tree names, in the tree's own order (below), collecting
  the drifted files.
- If any files drifted, push a `ModuleDrift` for this module: its `module` is the module,
  its `target` is `target`, its `files` are the drifted files, and its `prompt_file` is the
  map's value for this module (the discovered prompt-file path), falling back to the module
  name itself when the map has no entry.

Return the collected `ModuleDrift`s in module order.

## Classifying one head-tree file

For one generated path the head tree names, with the blob hash the head tree records for
it (`expected_hash`, `Some` of the head-recorded store blob name):

- Reconstruct the `baseline` as `baseline_file_content(provider, module, target, path)`,
  the exact head-tree blob content (`None` when the reducer has no such path, though the
  path came from the head tree, so it is normally `Some`). A `store_reduce::ReduceError`
  is returned as its `Display` string.
- Resolve the head-tree path to its on-disk generated file under `root` (the target's
  generated root joined with the path, through `paths_core`, PIN-AT-GEN), and render the
  file's workspace-root-relative posix path as the `DriftedFile.file`, so the drift
  report's file line prints the same path space the pre-store detector printed.
- If the resolved path does **not** exist on disk, the file is drifted with reason
  `Missing`: a `DriftedFile` with the `expected_hash` and `baseline` as above, `actual_hash`
  `None`, `current` `None`, and `diff` `None`.
- Otherwise read the current content off disk (propagating any I/O error as its display
  string) and compute `actual_hash` as `store_hash::object_name(ObjectKind::Blob,
  file_bytes)` over the exact on-disk bytes. If `expected_hash` equals `Some(actual_hash)`,
  the file is clean (no drift). Otherwise it is drifted with reason `Edited`: a `DriftedFile`
  with the `expected_hash`, `baseline`, `actual_hash` as `Some(actual_hash)`, `current` as
  `Some(content)`, and `diff` as the `unified_diff` of the baseline and the current content
  when a baseline exists (`None` when there is no baseline).

The baseline content is the exact head-recorded blob, byte-identical to what the journal
patch-replay reconstructed, so the `diff` an edited-with-baseline file renders
(`text_diff::unified_diff(baseline, current)`) is byte-identical to the pre-store diff, and
the `reconcile_derive` inputs it feeds are byte-identical.

## Byte-identity and the sanctioned hash-scheme rewrite (DD-R2)

The two consumer renderers were read to establish which `DriftedFile` fields render:

- `reconcile_derive` reads only `file`, `reason`, `current`, and `diff`, and its
  `build_reconcile_files` emits either the recorded `diff` verbatim or `unified_diff("",
  current)`. Both are byte-identical in this variant (the diff and current content are the
  same bytes), so the reconcile path renders byte-identically and needs no golden rewrite.
- `drift::format_gen_drift_report` renders `expected_hash` and `actual_hash` directly in two
  branches: an edited file with no recoverable or blank diff prints `recorded: {expected_hash
  or (none)}` and `current:  {actual_hash or (none)}`, and a missing file prints `recorded
  hash: {expected_hash}`. This variant fills those fields with the store hash scheme (the head
  tree's recorded store blob name and the on-disk `store_hash::object_name(Blob, ...)`), a
  different scheme from the pre-store `hash::content_hash`, so the exact hash bytes those two
  branches print change. The drift goldens that exercise the missing-file branch or the
  edited-with-no-recoverable-diff branch are sanctioned C5 rewrites, enumerated in the
  execution NOTES; the edited-with-diff branch renders only `diff` and stays byte-identical.

## Attribution scope (flagged design decision)

The pre-store detector skipped a target whose map record carried `unattributed: true`. The
store exposes no HEAD attribution-presence query, and the store's own single classification
policy makes the head generated tree the drift authority: an edited file classifies `Drifted`
ahead of `Unattributed` in the reducer's pinned precedence (the policy `statusclass_io`
already pins on the CLI side). This variant therefore reports drift over every enumerated
module's head generated tree and does not separately skip an unattributed target. A matched
(unedited) file under an unattributed target produces no `DriftedFile` regardless, exactly as
the pre-store skip produced none; the only observable difference is an edited file under an
unattributed target, which this variant reports as drift and the pre-store detector skipped.
This is flagged for orchestrator confirmation against the drift goldens: if any drift golden
expects an edited file under an unattributed target to be skipped, that golden is a C5 item
or the variant needs an attribution-presence signal added, and this decision must not ship
without that confirmation.

## Test and code discipline

This shell declares no given/expect frontmatter corpus of the pure kind, so its `tests:` field is
empty; its behavior is pinned by the conformance drift scenarios and by the dedicated tests this
section names. The crate carries dedicated tests over an in-memory `store_reduce::ObjectProvider`
built entirely from the real upstream `store_objects`, `store_tree`, and `store_hash` builders (the
reducer's own in-memory provider pattern, so no object name is transcribed) plus a `tempfile` root
holding the on-disk generated files, each named for what it pins and none discharging another. Each
fixture publishes the file blobs, builds the generated tree over them with `store_tree` and publishes
the tree and every subtree, builds a `store_objects::ModuleState` naming that tree for the target,
publishes it, builds a `store_objects::Snapshot` whose root entry names that module-state and an event
head, publishes it, and sets HEAD to the snapshot's name; module `greeting`, target `rust`, and the
generated root run through the corpus. Enumerate the case families by name, each owed its own dedicated
test:

- **DD_CLEAN_FLAT**: a flat head-tree file whose on-disk store blob name equals the head-recorded hash
  produces no `ModuleDrift`.
- **DD_EDITED_FLAT**: an edited flat file whose on-disk bytes differ produces one `ModuleDrift` with one
  `Edited` `DriftedFile` whose `diff` equals `text_diff::unified_diff(baseline, current)` over the exact
  baseline and current bytes (never a transcribed diff), whose `expected_hash` equals the head-recorded
  store blob name, and whose `actual_hash` equals `store_hash::object_name(Blob, on-disk bytes)`.
- **DD_EDITED_NESTED**: an edited file the head tree names through a nested subtree (for example
  `src/lib.rs`) produces one `Edited` `DriftedFile` whose `file` is the workspace-relative posix path of
  the on-disk generated file (the target generated root joined with the nested tree-relative path), so
  the nested path resolves and renders in the same path space the pre-store detector printed, distinct
  from the flat case.
- **DD_MISSING**: a deleted file (its resolved on-disk path does not exist) produces one `Missing`
  `DriftedFile` with `actual_hash` `None`, `current` `None`, and `diff` `None`, carrying the
  head-recorded `expected_hash`.
- **DD_HASH_BRANCH**: an edited file whose `expected_hash` (the head-recorded store blob name) and
  `actual_hash` (`store_hash::object_name(Blob, on-disk bytes)`) are asserted to their exact
  store-scheme literal values, pinning the two hash fields `drift::format_gen_drift_report` renders in
  its `recorded:`/`current:` and `recorded hash:` branches, so the DD-R2 sanctioned C5 hash-scheme
  golden rewrite is grounded in a test that fixes exactly the changed bytes rather than deferring the
  branch untested; both literals are obtained from the same upstream `store_hash::object_name` over the
  same bytes, never transcribed.
- **DD_MODULE_ABSENT**: a module in `modules` whose `tree_at` is `Ok(None)` (absent from HEAD or with no
  generated tree for the target) is skipped and contributes no `ModuleDrift`.
- **DD_CURRENT_ONLY**: a current-state-only module whose root entry's event head is the genesis sentinel
  and whose head module-state is seeded from the surviving working files exactly as migration writes it
  drifts against its head generated tree exactly as a historied module does, its baseline and recorded
  blob hash read from the head tree independent of the event head, proving detection is head-anchored
  and never event-anchored.
- **DD_SCOPED**: `detect_gen_drift` over a single-entry `modules` map (the map the adapter builds for a
  `Some(scope)` seam call) detects only that one module, proving the scope-agnostic function reports
  exactly the modules its handed map names.
- **DD_ALL**: `detect_gen_drift` over a two-module `modules` map (the map the adapter builds for a
  `None` seam call) with drift in each returns the `ModuleDrift`s in module-key order, each carrying its
  discovered `prompt_file`, proving all-module discovery.
- **DD_MISSING_OBJECT**: a head tree naming a subtree or blob object the provider does not hold surfaces
  a loud `store_reduce::ReduceError::MissingObject` returned as its `Display` string, never a silently
  dropped file.
- **DD_CORRUPT_OBJECT**: a head object whose bytes fail verification surfaces a loud
  `store_reduce::ReduceError::CorruptObject` returned as its `Display` string, never a silently dropped
  file.

Each test asserts the exact `DriftReason` variant and the exact field values, never a weakening into an
`is_some` or a length-only check where a value is pinned, and never a transcribed hash: every asserted
hash is obtained from the same upstream `store_hash::object_name` the code uses, over the same bytes, so
the corpus is fixture-derived. The loud-object cases assert the exact `ReduceError` variant carried in
the returned `String`, never a mere `is_err`. These are named tests, never counted against the
conformance drift scenarios that pin the end-to-end report.

Write no explanatory line or block comments in the generated code, and no doc comment on any
private item. The crate keeps its module-level `//!` summary. Every public function carries a
`///` doc comment restating its contract. Beyond the module summary and these public-item doc
comments the code carries no commentary of any kind, and no doc comment contains a doctest
code block. Use no em dashes anywhere in the generated code, including inside string literals
and doc comments.
