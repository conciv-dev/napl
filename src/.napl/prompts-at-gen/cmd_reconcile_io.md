# The `napl reconcile <target>` command over the content-addressed store

This module is the store-backed command shell for `napl reconcile`: it folds drifted hand
edits back into the prompt, the durable source of truth. It replaces the journal-and-map
shell: where the old command read `map.json` and `journal.jsonl`, computed the drift baseline
by replaying journal patches, and recorded its result by appending a reconcile journal entry
and rewriting the map, this variant reads the exact drift baseline from the store (the exact
head-recorded blobs to diff against, with no patch replay and a loud verification failure),
and records each reconcile as a store `reconcile` event committed through the transaction
protocol. For each drifted module it runs the configured coding agent with a reconcile task
that amends the prompt so a future regeneration reproduces the edited behavior, then accepts
the edited source as the new baseline, commits a reconcile event, and leaves the module stale
for the next gen. Every path reads or writes the real filesystem or the store or spawns the
agent, so this is an **I/O shell**, not a pure module: it declares no given/expect corpus. Its
behavior is pinned by the conformance suite (the reconcile scenarios) and its printed lines,
their order, and its exit code must remain byte-compatible with the pre-store command, modulo
the one sanctioned journal-path line noted below: the same detect-then-amend-then-accept order
and the same printed lines in the same order.

The accept-baseline-then-stay-stale semantics are preserved exactly. Reconcile accepts the
edited generated files as the new baseline (so a re-run finds no drift) yet leaves the module
prompt-stale (so the next `napl gen` regenerates from the amended prompt): in store terms the
committed reconcile advances the module's generated tree to the accepted on-disk tree while
leaving the module-state's prompt identity unchanged at its pre-reconcile prompt blob, so the
on-disk amended prompt no longer matches the head prompt blob and the module classifies
prompt-stale. This mirrors the pre-store command, which updated the map's recorded file hashes
to the accepted files yet never advanced `prompt_hash_at_gen`.

The error-carrying operations return `Result<i32, String>` where the `String` is the bare
error message. The CLI shell that wraps this module maps that string into its own error type
unchanged, so it must be byte-identical to what the CLI already surfaces: a store read or
commit failure and a drift-detection failure are the strings those operations return; a
directory-walk failure is the I/O error's display (`to_string`); a file-read, file-write, or
mode-change I/O failure is the I/O error's display (`to_string`); a duplicate-module failure is
the exact duplicate-module message; and a frontmatter failure is the exact message text
described below, with no prefix or wrapping.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned by the
toolchain. Leave it alone. Create this module as its own member crate in a subdirectory named
`cmd_reconcile_io/`: `cmd_reconcile_io/Cargo.toml` (package name `cmd_reconcile_io`) and
`cmd_reconcile_io/src/lib.rs`. Touch nothing outside `cmd_reconcile_io/`. Ensure `cargo test`
passes from the workspace root before finishing. Add no external dependencies.

## The injected seams

Four behaviors this command needs cannot be reached purely from this crate, so they are passed
in as function references, exactly the seam pattern the process and healing shells already use.

- The coding-agent run is injected as `run_agent: &dyn Fn(&str) -> Result<(), String>`. It
  receives the reconcile task text, drives the configured engine to amend the prompt file in
  place, and returns `Ok(())` on success or `Err(message)` carrying the bare error string on
  failure. This module never resolves the engine, the model, the agent tools, or the backend
  itself: all of that engine dispatch stays in the wrapping CLI shell, which builds this
  closure. When the closure returns `Err`, return that string unchanged.
- The clock is injected as `now: &dyn Fn() -> String`. Each committed reconcile event is stamped
  with `now()`. This module never reads the wall clock itself.
- **Store-backed drift detection** is injected as `detect_drift: &dyn Fn(&str, Option<&str>) ->
  Result<Vec<drift::ModuleDrift>, String>`, mapping a target and an optional module scope to
  the drifted attributed files, computed from the store's exact head baseline
  (`store_reduce::drift_baseline`), no patch replay, a verification failure surfaced loud. Each
  returned `DriftedFile`'s `baseline` is the exact head-recorded blob content for that path, so
  the reconcile patches diff against exact bytes. The wrapping CLI builds this closure over the
  `driftdetect_io` store variant's `detect_gen_drift(provider, root, target, modules)`, capturing
  the store provider, the project root, and the discovery-supplied module-to-prompt-file map; given
  a target and an optional module scope, the adapter selects the module map to detect over (the full
  discovery map when the scope is `None`, or the single-entry submap for the scoped module when it is
  `Some`) and calls `detect_gen_drift` over it. The seam shape `(target, module_scope)` is thus a
  thin glue adaptation over `detect_gen_drift`; there is no signature change and no PIN-AT-GEN, the
  adapter contract being fixed here.
- **The reconcile-commit transaction** is injected as `commit_reconcile: &dyn
  Fn(&ReconcileCommit) -> Result<u64, String>`, which commits one module's reconcile as a full
  store transaction and returns the ordinal the commit allocated. It publishes the accepted
  generated blobs and the accepted generated tree, builds the module's new module-state (the
  accepted generated tree for the target, with the module's prior head prompt blob, block
  index, mapl, ir, attribution, and other targets carried unchanged, so the prompt identity
  does not advance), builds the `reconcile` event (`store_objects::EventPayload::Reconcile` with
  `driftSummary` and `amendmentBundle`), stamps it with `now()`, allocates its ordinal in the
  commit critical section, advances HEAD by compare-and-set, writes the commit marker, and
  installs to HEAD (which reinstalls the demoted `map.json` cache). This is the gen-transaction
  protocol carried by the gen family, exposed as `cmd_gen_io`'s single public commit entry
  `commit_event(store_root, live_tree, provider, batch_id, engine, now, commit: &EventCommit) ->
  Result<u64, String>` accepting the `EventCommit` enum. The wrapping CLI builds this closure to map
  a `ReconcileCommit`'s fields onto `cmd_gen_io::EventCommit::Reconcile { module, target, prompt_file,
  accepted_files, drift_summary, amended_prompt }` and call `commit_event`, so the reconcile seam
  discharges against that one pinned commit signature rather than an aspirational entry. This shell
  never re-derives the transaction protocol. The global gen lock and per-domain locking are the
  transaction's own concern behind this closure.

Expose a public struct `ReconcileCommit` carrying exactly the inputs the transaction needs: the
`module`, the `target`, the `prompt_file`, the accepted files as their relative paths paired
with their current bytes, the drift summary string, and the amended prompt bytes (for the
amendment bundle). The transaction consumes it and returns the allocated ordinal.

## The frontmatter error contract

`parse_frontmatter`'s own error `Display` rewords the messages the CLI's contract depends on,
so this module does not print that `Display`. Instead, when `parse_frontmatter` fails, convert
the `FrontmatterError` into exactly these message strings (the pinned observable contract) and
return it as the `Err`:

- `MissingFrontmatter` becomes:

        missing YAML frontmatter: a prompt file must start with a --- delimited block

- `InvalidYaml(inner)` becomes `invalid YAML frontmatter: {inner}` where `{inner}` is the inner
  `serde_yaml` error's `Display`.
- `EmptyModule` becomes:

        module must not be empty

- `InvalidTestField { field, .. }` becomes `{field} must be a mapping` where `{field}` is the
  variant's `field`.

## Builds on other modules of this workspace

Use each module's public API. Do not reimplement its types or logic, and do not depend on any
hand-written crate.

- **`paths_core`** (`../paths_core`): `resolve_paths(root: &Path) -> NaplPaths` resolves the
  project paths, the store variant exposing the store root and `lock_path`. `rel_to(root:
  &Path, path: &Path) -> String` renders a path relative to `root` in posix form. The
  store-root accessor name is verified at gen time (PIN-AT-GEN).
- **`paths_walk`** (`../paths_walk`): `find_prompt_files(root: &Path, aliases: &[String]) ->
  std::io::Result<Vec<PathBuf>>` discovers every prompt file under `root`, in sorted order.
- **`store_io`** (`../store_io`): `store_io::DiskProvider::open(root: &Path) -> DiskProvider`
  opens the read provider implementing `store_reduce::ObjectProvider`, used where the shell must
  read HEAD directly.
- **`store_reduce`** (`../store_reduce`): the `ObjectProvider` trait; the drift baseline is read
  through the injected `detect_drift` seam over `store_reduce::drift_baseline`, never a map read.
- **`store_objects`** (`../store_objects`): `store_objects::EventPayload::Reconcile` and its
  `ReconcileFields` (`drift_summary` serde `driftSummary`, `amendment_bundle` serde
  `amendmentBundle`), the reconcile event payload the transaction builds; referenced so the
  `ReconcileCommit` inputs align with it.
- **`discovery_core`** (`../discovery_core`): `find_duplicate_module(files: &[(String, String)])
  -> Option<String>` returns the exact duplicate-module message when two prompts declare the
  same module. `module_paths_from(files: &[(String, String)]) -> BTreeMap<String, String>` maps
  each declared module name to its prompt file's relative path.
- **`reconcile_derive`** (`../reconcile_derive`): `editable_drifted(files: &[DriftedFile]) ->
  Vec<&DriftedFile>` returns the drifted files that can be folded back, in their original order.
  `build_reconcile_files(files: &[DriftedFile]) -> Vec<ReconcileFile>` builds the per-file
  reconcile inputs from the same slice.
- **`drift`** (`../drift`): `ModuleDrift` has public fields `module: String`, `prompt_file:
  String`, and `files: Vec<DriftedFile>`. `DriftedFile` has public fields `file: String`,
  `expected_hash: Option<String>`, and `baseline: Option<String>`, whose `baseline` is now the
  exact head-recorded blob content the store baseline supplies.
- **`prompts`** (`../prompts`): `build_reconcile_task(module: &str, prompt_file: &str, body:
  &str, files: &[ReconcileFile]) -> String` builds the coding-agent task text. `ReconcileFile`
  is the per-file reconcile input.
- **`incremental`** (`../incremental`): `diff_body_lines(old_body: &str, new_body: &str) ->
  BodyLineDiff` diffs two prompt bodies; `BodyLineDiff` has a public field `unified: String`.
- **`text_diff`** (`../text_diff`): `unified_diff(before: &str, after: &str) -> String` renders
  a unified diff.
- **`store_hash`** (`../store_hash`): `store_hash::object_name(kind: store_hash::ObjectKind,
  payload: &[u8]) -> String` with `store_hash::ObjectKind::Blob` computes an accepted file's
  store blob name where the shell needs one for the drift summary; the retired
  `hash::content_hash` scheme is not used.
- **`schemas_frontmatter`** (`../schemas_frontmatter`): `parse_frontmatter(raw: &str) ->
  Result<ParsedPrompt, FrontmatterError>` parses a prompt. `ParsedPrompt` has a public field
  `body: String`. `FrontmatterError` is an enum whose variants are `MissingFrontmatter`,
  `InvalidYaml(serde_yaml::Error)`, `EmptyModule`, and `InvalidTestField { test_name: String,
  field: &'static str }`.

The prompt-file aliases are resolved through `paths_core`'s lock reader
(`load_prompt_aliases(lock_path)`), unchanged by the store migration and never failing.

## `run(root, target, module, run_agent, now, detect_drift, commit_reconcile) -> Result<i32, String>`

`run(root: &std::path::Path, target: &str, module: Option<&str>, run_agent: &dyn Fn(&str) ->
Result<(), String>, now: &dyn Fn() -> String, detect_drift: &dyn Fn(&str, Option<&str>) ->
Result<Vec<drift::ModuleDrift>, String>, commit_reconcile: &dyn Fn(&ReconcileCommit) ->
Result<u64, String>) -> Result<i32, String>`. Reconcile the drifted files of `target`,
optionally scoped to a single `module`. Proceed in exactly this order.

1. Resolve the paths with `resolve_paths(root)`.

2. Resolve the prompt aliases with `load_prompt_aliases(lock_path)`.

3. Discover the prompt files with `find_prompt_files(root, &aliases)`, returning the I/O error's
   display string on failure.

4. Build a list of `(raw, rel)` pairs from the discovered prompt files: for each file, attempt
   to read its contents, and when the read fails, skip that file (do not error); otherwise pair
   its contents with its path rendered relative to `root` by `rel_to`.

5. Check for duplicate module declarations by passing the collected pairs to
   `find_duplicate_module`; when it returns `Some(message)`, return `Err(message)` at once.

6. Detect drift with `detect_drift(target, module)`, returning its `Err` unchanged on failure.
   The store baseline is exact; a baseline verification failure surfaces as that seam's loud
   error string.

7. If there are no drifts, print exactly one line, `nothing to reconcile — no drifted files for
   target '{target}'.`, and return `Ok(0)`.

8. Run the reconcile loop (below), tracking a reconciled-modules total and a reconciled-files
   total. When the loop fails, return its `Err`. Otherwise print exactly one line, `reconciled
   {modules} module(s), {files} file(s)`, where `{modules}` and `{files}` are the totals the
   loop accumulated, and return `Ok(0)`.

There is no map read, no map write, no journal read, no journal skip-warning printing, and no
global gen-lock acquire in this shell: the demoted `map.json` cache is reinstalled by the
transaction's installer, and locking is the transaction's concern. Removing the journal
skip-warning print changes no output for a clean store, which records no corrupt lines to skip.

## The reconcile loop

For each `ModuleDrift` in the detected drifts, in order:

1. Compute the editable files with `editable_drifted(&drift.files)`. Let `missing` be the count
   of `drift.files` minus the count of editable files. When `missing` is greater than zero,
   print exactly this line:

        note: {missing} file(s) in module {module} were deleted, not edited — skipping them (run 'napl gen {target} --module {module} --force' to restore).

   indented by two leading spaces, where `{module}` is `drift.module` (both occurrences) and
   `{target}` is the target. When the editable list is empty, skip to the next drift without
   printing anything else for this one.

2. Print exactly this line (no leading indent), where `{count}` is the editable count:

        reconcile {module} ({target}) — {count} drifted file(s) from {prompt_file}

   using `drift.module`, the target, and `drift.prompt_file`.

3. Read the prompt file at `root` joined with `drift.prompt_file`; on an I/O read failure return
   the I/O error's display string. Parse its frontmatter with `parse_frontmatter`, converting a
   failure into the frontmatter-error message above and returning it as `Err`; keep its `body`
   as the before-body.

4. Build the reconcile inputs with `build_reconcile_files(&drift.files)` and the task text with
   `build_reconcile_task(&drift.module, &drift.prompt_file, &before_body, &files)`.

5. Print exactly this line, indented by two leading spaces:

        amending prompt {prompt_file} via the coding agent

   using `drift.prompt_file`. Then run the agent with `run_agent(&task)`, returning its `Err`
   string unchanged on failure.

6. Read the prompt file again; on an I/O read failure return the I/O error's display string.
   Parse its frontmatter (same conversion as before) and keep its `body` as the after-body. The
   prompt diff is the empty string when the before-body and after-body are equal, otherwise the
   `unified` field of `diff_body_lines(&before_body, &after_body)`. Keep the full re-read prompt
   text as the amended prompt bytes for the commit's amendment bundle.

7. Collect the accepted files and re-lock them. Start an empty accepted-files list. For each
   editable drifted file, in order:

   a. Read the source file at `root` joined with the file's path; on an I/O read failure return
      the I/O error's display string. This is the accepted current content.

   b. Re-lock the file at its path to read-only (mode `0o444`); on an I/O failure return the I/O
      error's display string. Then print exactly this line, indented by two leading spaces:

            accepted {file} as the new baseline (re-locked 0444)

      using the file's path.

   c. Add the file to the accepted-files list, its path with every platform path separator
      replaced by a forward slash paired with its accepted content, and increment the
      reconciled-files total.

   The drift patch for each accepted file, if the transaction records per-file patches, is the
   `unified_diff(baseline, current)` where `baseline` is the file's `baseline` field (the exact
   head blob content, empty string when absent) and `current` is the accepted content; the
   transaction owns whether it stores that patch in the amendment bundle.

8. Commit the reconcile with `commit_reconcile(&reconcile_commit)`, where `reconcile_commit`
   carries `drift.module`, the target, `drift.prompt_file`, the accepted-files list, a drift
   summary string over the accepted files, and the amended prompt bytes. Return its `Err`
   unchanged on failure. It returns the allocated ordinal. Then print exactly this line,
   indented by two leading spaces, where `{count}` is the number of accepted files, `{gen}` is
   the returned ordinal, and `{store}` is `rel_to(root, store_root)`, which resolves to exactly
   `.napl/store`:

        journal: reconcile #{gen} recorded ({count} file patch(es)) -> .napl/store

   The `-> .napl/store` tail of this line is the one sanctioned observable change from the pre-store
   command, which pointed at the retired `journal.jsonl`, and it is pinned here now, not deferred:
   the leading token stays the literal `journal:`, and the reconcile goldens that pin the trailing
   path are updated to `.napl/store` at the Phase C5 landing. The `journal: reconcile #{gen} recorded
   ({count} file patch(es))` prefix is preserved verbatim, with `{gen}` the committed ordinal. Then
   print exactly this line, indented by two leading spaces:

        module {module} left stale — run 'napl gen {target}' to regenerate from the amended prompt

   using `drift.module` and the target. Increment the reconciled-modules total.

## The pinned diagnostic strings

The lines this module prints are the observable contract the reconcile scenarios pin, each
transcribed byte for byte, including the em dashes preserved verbatim from the pre-store
command (the em-dash-removal lane, which also touches this command, is a separate sanctioned
edit; this store variant preserves the current bytes and defers de-dashing to that lane):

- `nothing to reconcile — no drifted files for target '{target}'.`
- `note: {missing} file(s) in module {module} were deleted, not edited — skipping them (run
  'napl gen {target} --module {module} --force' to restore).` (indented two spaces)
- `reconcile {module} ({target}) — {count} drifted file(s) from {prompt_file}`
- `amending prompt {prompt_file} via the coding agent` (indented two spaces)
- `accepted {file} as the new baseline (re-locked 0444)` (indented two spaces)
- `journal: reconcile #{gen} recorded ({count} file patch(es)) -> .napl/store` (indented two spaces;
  the `-> .napl/store` tail is the sanctioned change, pinned now, goldens updated at C5)
- `module {module} left stale — run 'napl gen {target}' to regenerate from the amended prompt`
  (indented two spaces)
- `reconciled {modules} module(s), {files} file(s)`

## Test and code discipline

This shell declares no given/expect frontmatter corpus of the pure kind, so its `tests:` field is
empty; its behavior is pinned by the conformance reconcile scenarios and by the dedicated tests this
section names. The crate carries dedicated tests that drive `run` over a `tempfile` project root
holding the prompt and generated files, with recording seams: a `detect_drift` closure that returns a
case-supplied `Vec<drift::ModuleDrift>` (or an `Err`), a `run_agent` closure that records the task text
and rewrites the prompt file (or returns an `Err`), a `commit_reconcile` closure that captures every
`ReconcileCommit` it is handed and returns a fixed ordinal, and a `now` closure returning a fixed
timestamp. Each case captures the shell's printed lines in order and asserts them byte for byte
including their em dashes and their two-space indents, asserts the exit code, and asserts the recorded
seam interactions; no case discharges another, and no pinned line or count is weakened into a substring
or an `is_ok` check. Enumerate the case families by name, each owed its own dedicated test:

- **RC_NONE**: `detect_drift` returns an empty list. `run` prints exactly `nothing to reconcile — no
  drifted files for target '{target}'.` and returns `Ok(0)`, and neither `run_agent` nor
  `commit_reconcile` is ever called.
- **RC_SINGLE**: one `ModuleDrift` with one editable `DriftedFile`. `run` prints, in order, the
  `reconcile {module} ({target}) — {count} drifted file(s) from {prompt_file}` header, the `amending
  prompt {prompt_file} via the coding agent` line, the `accepted {file} as the new baseline (re-locked
  0444)` line, the `journal: reconcile #{gen} recorded ({count} file patch(es)) -> .napl/store` line
  with the seam's returned ordinal, the `module {module} left stale ...` line, and the final `reconciled
  1 module(s), 1 file(s)` line, and returns `Ok(0)`. It calls `run_agent` once and `commit_reconcile`
  once; the captured `ReconcileCommit` carries the `module`, the `target`, the `prompt_file`, the one
  accepted file as its forward-slashed relative path paired with its current bytes, the drift summary,
  and the re-read amended prompt bytes.
- **RC_RELOCK**: the same shape as RC_SINGLE, additionally asserting the accepted file's on-disk mode is
  exactly `0o444` after the run, proving the shell re-locks the accepted baseline.
- **RC_DELETED_NOTE**: a `ModuleDrift` some of whose files are deleted (not editable). `run` prints the
  `note: {missing} file(s) in module {module} were deleted, not edited ...` line with the correct
  `{missing}` count, then reconciles the editable remainder, proving the note precedes the reconcile.
- **RC_ALL_DELETED**: a `ModuleDrift` whose editable list is empty (every file deleted). `run` prints
  the note line and then skips the module with no `reconcile` header, no `amending` line, and no
  `commit_reconcile` call for it.
- **RC_MULTI**: two `ModuleDrift`s. `run` reconciles both in detected order, calls `commit_reconcile`
  twice, accumulates the totals, and prints `reconciled 2 module(s), {files} file(s)` with the summed
  file count.
- **RC_MODULE_SCOPE**: `run` is called with `module` `Some(m)`. It calls `detect_drift(target,
  Some(m))`, and the recorded seam call carries exactly that scope, proving the optional scope is
  threaded to the seam unchanged.
- **RC_DRIFT_ERR**: `detect_drift` returns `Err(message)`. `run` returns that exact `Err(message)`
  unchanged and never calls `run_agent` or `commit_reconcile`.
- **RC_AGENT_ERR**: `run_agent` returns `Err(message)`. `run` returns that exact `Err(message)`
  unchanged and never calls `commit_reconcile` for that module.
- **RC_FRONTMATTER_ERR**: the drifted module's prompt file has malformed frontmatter. `run` returns the
  exact pinned frontmatter-error message for the failing variant (for a missing block, `missing YAML
  frontmatter: a prompt file must start with a --- delimited block`) and never calls `commit_reconcile`.
- **RC_DUPLICATE**: two discovered prompts declare the same module. `run` returns the exact
  `find_duplicate_module` message as `Err` before any drift detection.

Each asserted line is the exact literal including its em dashes and its indentation, never a prefix and
never a recomputed value; every asserted `ReconcileCommit` field is compared to the exact captured
value; and these named tests are never counted against the conformance reconcile scenarios that pin the
end-to-end command.

## Notes to the generator

Write no explanatory line or block comments in the generated code, and no doc comment on any
private item. The crate keeps its module-level `//!` summary. Every public function and every
public type and its public fields whose name alone does not convey the contract carry a `///`
doc comment restating the contract. Beyond the module summary and these public-item doc
comments the code carries no commentary of any kind. Use no em dashes anywhere in the generated
code except inside the pinned diagnostic strings above that carry their em dash verbatim as the
pinned observable contract requires.
