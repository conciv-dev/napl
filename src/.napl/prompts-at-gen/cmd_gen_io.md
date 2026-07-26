# The `napl gen <target>` command over the content-addressed store

This module is the I/O skeleton of the generator: it runs the coding agent that writes
target code from prompts, gates each module on its test command, locks the accepted
files, derives the IR, the span attribution, and the machine layer, and records every
accepted gen as a real commit into the NAPL content-addressed store. It is the
orchestration counterpart of the toolchain's `gen` flow, and it is the last and largest
command shell to be generated. Every path reads or writes the real filesystem, spawns a
subprocess, drives the coding agent, or commits store objects, so this is an **I/O
shell**, not a pure module.

This revision replaces the retired append-only `journal.jsonl` and the authority role of
`map.json` with the store transaction protocol. There is no journal to read, append, or
heal; the reducer over the content-addressed store answers every query the old journal
answered, and each accepted gen is a commit that publishes content objects, records a
provenance event, advances a snapshot, and installs the result behind a durable stamp.
`map.json` is no longer authority: it is a snapshot-wide derived view installed as part
of the commit. The observable behavior every other consumer depends on, the same order of
operations, the same printed lines in the same order, the same attribution, IR, and
machine-layer writes, the same file locking, and the same exit code, is preserved; the
provenance record moves from the journal to the store, and the conformance goldens that
pinned journal and map bytes are reconciled to store-export assertions at the Phase C5
landing, not here.

The error-carrying operations return `Result<i32, String>` where the `String` is the
bare error message. The CLI shell that wraps this module maps that string into its own
error type unchanged, so every message must be byte-identical to what the CLI already
surfaces: a store, lock, map, or attribution read or write failure is the string that
operation returns; a directory-walk, file-read, file-write, or mode-change I/O failure is
the I/O error's display (`to_string`); a duplicate-module failure is the exact
duplicate-module message; a frontmatter failure is the exact message text described
below; and the generator's own failures (drift blocked, code generation failed,
attribution failed, no-op check failed, undeclared dependency) are the exact strings
pinned below, with no prefix or wrapping. A `store_io::StoreIoError` or a
`store_reduce::ReduceError` that reaches the caller is surfaced as its bare context
string, mapped to the same `Result<i32, String>` contract, never wrapped.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned by
the toolchain. Leave it alone. Create this module as its own member crate in a
subdirectory named `cmd_gen_io/`: `cmd_gen_io/Cargo.toml` (package name `cmd_gen_io`)
and `cmd_gen_io/src/lib.rs`. Touch nothing outside `cmd_gen_io/`. Ensure `cargo test`
passes from the workspace root before finishing. You may add the `serde_yaml` and
`serde_json` crates from crates.io as dependencies (they parse the coding agent's and the
derivation model's YAML responses); add no other external dependencies and depend on no
hand-written crate.

The generated Rust carries zero ordinary code comments: no `//` line comments and
no `/* */` block comments anywhere, in runtime code or tests. The code must be
self-explanatory. Where a note earns its place it is a `///` doc-comment on a
public item only, matching the workspace convention; every other explanation of
how or why the code works is omitted rather than written as a comment. Use no em dashes
anywhere in the generated code, including inside string literals and doc comments; the
two em dashes the pinned stdout lines carry are U+2014 characters that the Rust source
expresses with the escape `\u{2014}`, described where each occurs.

## The store this module commits to

Every accepted gen is a commit into the content-addressed store rooted at
`{root}/.napl/store`, laid out and owned by the `store_io` shell. Call that directory the
store root. This module never reads or writes a store file by hand: it composes the store
crates through their public API, and it never reimplements their types, their canonical
serialization, their hashing, or their filesystem layout. Use each store module's public
API. Do not reimplement its types or logic, and do not depend on any hand-written crate.

- **`store_hash`** supplies `ObjectKind` and object naming; this module never frames an
  envelope or hashes an object by hand.
- **`store_objects`** supplies the `ModuleState`, `Event`, `Snapshot`, `RootEntry`,
  `TargetArtifacts`, `EventPayload`, `GenFields`, `DerivationFields`, `AuditFields`,
  `MoveFields`, `StateRef`, `GenMode`, `GenOutcome`, and `DerivationOutcome` types, their
  validators `validate_module_state`, `validate_event`, `validate_snapshot`, and their
  naming functions `module_state_object_name`, `event_object_name`,
  `snapshot_object_name`. This module builds every provenance and state object through
  these types and names them through these functions; it never spells an object's bytes or
  its hash by hand. The `Event` type carries the additive `attemptId` field and the
  `GenFields` and `DerivationFields` types carry the additive `diagnostics` list this
  protocol writes.
- **`store_reduce`** supplies the typed query layer over the store: the `ObjectProvider`
  trait, `prompt_bytes_at_head`, `bundle_since` with `BundleMode` and `BundleQuery`,
  `drift_baseline` with `DriftBaseline`, and `tree_at`. This module reads the store only
  through the reducer and through a directly resolved HEAD snapshot as described below; it
  never walks the object set itself.
- **`store_txn_core`** supplies `AttemptMarker`, `AttemptState`, `CommitMarker`,
  `attempt_disposition` with `AttemptOutcome`, and `plan_install_steps`. This module reads
  a surfaced attempt marker's fields and drives the pure disposition decision; it never
  reimplements a decision the core owns.
- **`store_io`** supplies the on-disk shell: `DiskProvider::open`, `publish_object`,
  `read_head`, `compare_and_set_head`, `write_commit_marker`, `delete_commit_marker`,
  `write_attempt_marker`, `read_attempt_marker`, `surface_attempt_markers` returning its
  `SurfacedAttempt` records, `delete_attempt_marker`, `install_to_head`, `recover`, and
  `janitor`. This module drives the commit critical section by composing these primitives;
  there is no store_io helper that commits a gen, so this module is the commit orchestrator.
  `surface_attempt_markers` is the read-only enumeration of the store's attempt markers with
  each owner's liveness verdict that the interrupted-event conversion pass consumes, and
  `delete_attempt_marker` and `delete_commit_marker` are the idempotent cleanup primitives
  the protocol calls after a marker is handled, so this module still writes no store file by
  hand.
- **`store_tree`**, **`store_blocks`**, **`store_diff`** supply the generated-tree,
  block-index, and prompt-diff and bundle types the content objects are built from and the
  reducer composes on. This module builds and validates those objects through their public
  builders and validators before publishing them.

The store root path is `paths.store_root` (the `.napl/store` directory under `root`); the
live tree the installer materializes into is the workspace `root` itself. When a store
primitive needs a per-writer owner token, the token is the transaction owner identity
described under the run signature; this module never invents a random token of its own and
never draws randomness for a token, a marker id, or a batch id.

## The three injected seams

Three behaviors this command needs cannot be reached from this crate, so they are passed
in as function references, exactly the seam the process, healing, reconcile, and watch
shells already use. This module never resolves the agent engine, the model, the agent
tools, or the backend itself; all of that engine and backend dispatch stays in the
wrapping CLI shell, which builds these closures.

- The coding-agent run is injected as `run_agent: &dyn Fn(&str, &std::path::Path,
  &[String]) -> Result<String, String>`. It receives the task text, the working directory
  the agent runs in, and the agent's allowed-tools list, drives the configured engine to
  write target files in that directory, and returns `Ok(output)` carrying the agent's
  captured output on success, or `Err(message)` carrying the bare error string on failure.
  When it returns `Err`, return that string unchanged.
- The derivation LLM call is injected as `complete: &dyn Fn(&str, &str) -> Result<String,
  String>`. It receives a system prompt and a user prompt, completes them through the
  configured model, and returns `Ok(response)` carrying the model's text or `Err(message)`
  carrying the bare error string. It is used only for deriving the IR, the attribution,
  and the machine layer.
- The clock is injected as `now: &dyn Fn() -> String`. Every event this module records is
  stamped with `now()`, exactly where the old journal entry was stamped with `now()`. This
  module never reads the wall clock itself.

## The engine identity and the process-liveness probe

Two further facts the store commit needs are passed in, not resolved here. The engine
identifier that stamps each event's `engine` field is passed as `engine: &str`; it is the
same identifier the CLI shell already resolves for the run, never the empty string for a
modern gen. The process-liveness probe the recovery pass and the janitor use to judge a
lock owner's liveness is passed as `is_alive: &dyn Fn(u64) -> bool` and the host
identifier as `this_host: &str`, exactly the probe and host `store_io::recover` and
`store_io::janitor` take. This module never reads a wall clock, shells out to a process
tool, or judges liveness itself; it hands these to the store shell, which drives the pure
decision core.

## The frontmatter error contract

`parse_frontmatter`'s own error `Display` rewords the messages the CLI's contract depends
on, so this module does not print that `Display`. Instead, when `parse_frontmatter` fails,
convert the `FrontmatterError` into exactly these message strings (this is the pinned
observable contract) and return it as the `Err`:

- `MissingFrontmatter` becomes:

        missing YAML frontmatter: a prompt file must start with a --- delimited block

- `InvalidYaml(inner)` becomes `invalid YAML frontmatter: {inner}` where `{inner}` is the
  inner `serde_yaml` error's `Display`.
- `EmptyModule` becomes:

        module must not be empty

- `InvalidTestField { field, .. }` becomes `{field} must be a mapping` where `{field}` is
  the variant's `field`.

## Constants

- The maximum number of code-generation attempts per module is three. Call it
  `MAX_ATTEMPTS`. The attribution derivation also uses `MAX_ATTEMPTS`; the IR and
  machine-layer derivations use two attempts each.
- The maximum number of source files fed to attribution and IR derivation is twenty-four.
- The maximum number of lines taken from any one source file when numbering it is five
  hundred.
- The no-captured-bundle sentinel is the all-zeros object name, sixty-four `0` characters.
  Call it `NO_BUNDLE`. It is the `taskBundle` an interrupted gen event records when the
  dead attempt captured no task bundle; it is a well-formed object name that no consumer
  dereferences.
- The genesis event-head sentinel and the genesis snapshot parent are each the all-zeros
  object name, sixty-four `0` characters, exactly as the store migration and the reducer
  fix it. Call it `GENESIS`. A module absent from a snapshot's root is unborn; a root
  entry whose `eventHead` is `GENESIS` has empty recorded history.

## Builds on other modules of this workspace

Use each module's public API. Do not reimplement its types or logic, and do not depend on
any hand-written crate. Each declared dependency is a sibling crate; read its real public
API from its own source rather than assuming a signature here.

The changed-set is derived by comparing the two hash snapshots directly, never through a
separate snapshot-diff dependency: the absolute paths whose hash in the after snapshot
differs from the before snapshot (present-and-changed or newly-present), sorted.

A schema validation error becomes a `String` through its `to_string()` wherever a
validation error must become a `String`. A store error becomes a `String` through its own
context string wherever a store error must become a `String`.

## `run(root, target, force, full, module, batch_id, engine, this_host, run_agent, complete, now, is_alive) -> Result<i32, String>`

`batch_id` is an input parameter, not minted here. In a batch sweep the wave-driver's
binding shell mints exactly one batch id per sweep and threads it into each delegated
per-module commit; a single-module CLI run mints its own trivially in the wrapping shell
before calling `run`. This module therefore always receives a `batch_id: &str` and never
generates one, draws no randomness for it, and never re-derives it inside the protocol.
The batch id is the transaction owner identity for this commit: it is the owner token
passed to `store_io::publish_object` and the owner of the commit marker, so every
per-module commit of one sweep commits under one writer identity and the HEAD critical
section serializes them. The batch id is never the attempt marker's key: one batch id names
the whole sweep, so keying every module's attempt marker by it would let each module's
attempt overwrite the prior module's. The attempt marker this run writes is keyed instead
by a per-attempt id unique to this module and target (the per-run attempt-marker section
below pins its format), and the batch id stays the transaction owner alone.

Resolve the paths with `resolve_paths(root)`. Acquire the gen lock with
`acquire_gen_lock(gen_lock_path)`, returning its `Err` unchanged. Before running the
locked body, run startup recovery (below) so a prior crash is repaired before this gen.
Run the locked body (below), capturing its result without returning early. Release the
lock with `release()`. Only after releasing, if recovery or the locked body failed, return
its `Err`. Otherwise print exactly one line to standard output, where `{generated}` and
`{skipped}` are the counts of the two lists the body returns:

        generated {generated}, skipped {skipped}

and return `Ok(0)`.

## Startup recovery

After acquiring the gen lock and before the locked body, run `store_io::recover(store_root,
root, this_host, is_alive)`, returning its `Err` context string unchanged. Recovery
repairs any commit marker a prior crash left (rolling a landed commit forward to HEAD or
collecting a dead writer's litter) so this gen starts from a clean, installed HEAD. Then
run the attempt-marker conversion pass (described under "Attempt-marker to interrupted-event
conversion"), which surfaces any dead-owner attempt marker `store_io` reports and records
its interrupted event through a normal commit, so a crashed prior attempt becomes a
queryable event rather than anonymous litter before this run writes anything new.

## The reducer provider

Every reducer query and every direct HEAD read this module makes goes through one
`store_reduce::ObjectProvider` over the store root, `store_io::DiskProvider::open(
store_root)`. Build it once at the start of the locked body and hand it to every query.
The disk provider answers `object_bytes` and `head_snapshot_hash` over the on-disk store;
this module never reads a store object file directly.

## Reading the committed HEAD state of a module

No reducer query returns a module's committed module-state name or its event-head name,
and the commit critical section needs both. Resolve them by reading the HEAD snapshot
directly through the provider: read `provider.head_snapshot_hash()`; when it is `None`
there is no committed history yet. Otherwise fetch the snapshot object bytes with
`provider.object_bytes(head)`, verify them with `store_hash::verify_object` against the
head name, and validate them with `store_objects::validate_snapshot`; a missing, corrupt,
or invalid head snapshot is a loud error carrying that name. From the validated snapshot
read its `seq` and its `root`. For the module under commit, its committed head state is
`root.get(module)`: when absent the module is unborn (no committed module-state, empty
event chain); when present it is the `RootEntry` carrying `module_state` (the committed
module-state name, the `stateBefore` for this gen per the state-before rule) and
`event_head` (the module's head event name, `GENESIS` when the module has empty recorded
history). This direct read is the only place this module deserializes a store object
itself, and it walks no spine and reads no body it does not need.

## The locked body

The locked body proceeds in exactly this order and returns two lists, the generated module
names and the skipped module names.

1. Resolve the target adapter with `get_adapter(target)`, returning its `Err` unchanged.
   Compute the target directory as `src_dir` joined with `target`. Create it (and its
   parents) on disk.

2. Write the guard files: for each name in `GUARD_FILE_NAMES`, write `GUARD_DOC` to the
   target directory joined with that name.

3. Refresh the workspace manifest with the current module unset (described under "The
   workspace manifest").

4. Build the attribution snapshot filter with `make_filter` over the adapter's four
   exclusion lists (`attribution_exclude_dirs`, `attribution_exclude_files`,
   `attribution_exclude_root_files`, `attribution_exclude_suffixes`), in that order.

5. Open the reducer provider `store_io::DiskProvider::open(store_root)` (above). Read the
   map cache with `read_map(map_path)` into a mutable local, returning its `Err` unchanged;
   the map is now a derived read-through cache, not authority, and is reinstalled as a
   snapshot-wide view by the commit, never written as the source of truth.

6. Resolve the prompt aliases with `load_prompt_aliases(lock_path)`, then discover the
   prompt files with `find_prompt_files(root, &aliases)`, returning the I/O error's display
   on failure.

7. Build the `(raw, rel)` pairs from the discovered prompt files: for each file, attempt to
   read its contents, skipping the file on a read failure; otherwise pair its contents with
   its path rendered relative to `root` by `rel_to`. Check for duplicate modules by passing
   the pairs to `find_duplicate_module`; when it returns `Some(message)`, return
   `Err(message)` at once.

8. Build the dependency summaries: a map keyed by each prompt file's path relative to `root`
   to a `DepSummary { module, summary }`, where `module` is the parsed frontmatter's module
   and `summary` is `first_meaningful_line(body)`. Skip any file whose read or frontmatter
   parse fails (do not error).

9. Compute the crate assignment (described under "The crate assignment") from the discovered
   prompt files and the target: it yields the per-crate merged sibling path-dependency sets.

10. Heal moved files (described under "Healing moved files"). This records a store `move`
    event for each relocated module rather than rewriting a journal, and reinstalls the map
    view; it never appends to a journal and never re-reads one.

11. When `force` is false, detect drift against the committed store (described under
    "Detecting drift"). When the drift list is non-empty, print
    `format_gen_drift_report(&drifts, target)` on its own line, then return an `Err` with
    exactly this message, where `{count}` is the sum over the drifts of each drift's file
    count and `{modules}` is the number of drifts:

        gen blocked: {count} generated file(s) across {modules} module(s) have drifted from their prompts for target '{target}'. Resolve the drift shown above, or pass --force to discard the edits and regenerate.

12. Start two empty lists, the generated module names and the skipped module names, then run
    the per-prompt loop below.

13. After the loop, return the two lists. The map cache is not written here as authority; it
    is reinstalled as a snapshot-wide view by each accepted gen's commit, so there is no
    end-of-body `write_map` authority write.

## Healing moved files

A module whose crate file moved on disk since its last gen is healed without a journal.
Detect the relocations with the store variant's detection surface,
`healing_io::detect_moved_files(&provider, root, paths, target, modules)`, which reads the
head generated tree through the reducer and the object provider, never the map, and returns
one `healing_io::PlannedMove` per relocation, each pairing its observable `HealedMove` with
its `healing_io::MoveCommit { module, target, healed_tree, context }` commit inputs;
propagate its `Err` (an ambiguity refusal or a store or build error) unchanged, committing
nothing on any error. For each `PlannedMove` in order, commit one store `move` event through
`commit_event` with `EventCommit::Move { module, target, healed_tree, context }` built from
that plan's `MoveCommit`, which publishes the healed tree objects, builds the module-state
whose target generated tree carries the recorded blob hashes at the moved paths, records the
`store_objects::EventPayload::Move(MoveFields { context })` event (the new location as
`stateAfter`, the old as `stateBefore`), advances HEAD, and reinstalls the map view as part
of the install. A relocation is a real committed event, queryable through the reducer's
`move_records`, not a journal line. When no relocation is detected, this step records
nothing.

## Detecting drift

Drift is detected against the committed store, not a journal or the map. For the module
under gen (or every discovered module when the run is not module-scoped), obtain the
head-anchored baseline generated tree with `store_reduce::drift_baseline(&provider, module,
target)`. Take a working-tree snapshot of the module's generated files with
`snapshot_hashes` over the target directory and the filter, and compare the working-tree
hashes against the baseline tree's entries by exact blob hash: a generated path whose
working hash differs from the baseline hash, or a baseline path absent from the working
tree, is a drifted file. Collect the drifted files per module into the same drift record
shape `format_gen_drift_report` consumes, so the printed report and the returned block
message are byte-identical to the pre-store detector. A `store_reduce::MissingObject` for a
module with no committed baseline is not drift; a module that has never been generated for
this target has no baseline to drift from and contributes no drift. The block message text
is unchanged from the pre-store command, verbatim as pinned in step 11.

## The per-prompt loop

For each discovered prompt file, in order:

1. Read the file, returning the I/O error's display on failure. Render its path relative to
   `root` by `rel_to` (call it the prompt rel). Parse its frontmatter, converting a failure
   into the frontmatter-error message and returning it as `Err`. Keep the frontmatter and the
   body. If the frontmatter's `targets` does not contain `target`, skip to the next file. Let
   `module` be the frontmatter's module. When `module` is scoped (the injected `module`
   argument is `Some(scope)`) and `module` is not that scope, skip to the next file.

2. Compute the machine extension with `machine_extension_for_prompt` over the file path.
   Compute the prompt hash with `content_hash` over the full raw file. Classify the module's
   committed status with `store_reduce::classify(&provider, module, target, &observed)` where
   `observed` carries the working prompt hash and the working generated-tree hash, and decide
   staleness from the classification and `force`: when `force` is false and the classification
   is `Clean` (the committed prompt matches the working prompt and nothing drifted), push
   `module` onto the skipped list, print the following line, and skip to the next file:

        skip    {module} ({target}) up to date

   Any non-`Clean` classification, or `force`, proceeds to gen. This replaces the map-only
   `is_prompt_gen_stale` check with the reducer's committed-state classification; the printed
   line is unchanged.

3. Build the dependency list for this module: every `DepSummary` from the summaries map whose
   key is not this prompt's rel, in the summaries map's order (its keys are sorted).

4. Print this line:

        gen     {module} ({target})

5. Read the declared crate with `declared_crate(raw)`. Let the member directory be the
   declared crate name when present, otherwise `module`. When a crate is declared: refresh
   that declared crate's toolchain-owned files (described under "The declared crate"), passing
   its merged path-deps from the crate assignment (an empty set when absent), then print this
   line:

        crate: {module} grouped into member crate '{crate_name}' as src/{module}.rs (Cargo.toml + lib.rs toolchain-owned)

   indented by two leading spaces, using the declared crate name for `{crate_name}`.

6. Refresh the workspace manifest with the member directory as the current module.

7. Build the task builder (described under "Mode selection"), which prints one `mode:` line,
   yields the gen mode, the task plan, and the unlock list, and unlocks the files: for
   each file in the builder's unlock list, when `root` joined with it exists, set its mode to
   `WRITABLE_MODE` (ignore any failure).

8. Compute the prior prompt hash at head: the `prompt_blob` of this module's committed head
   module-state, when the module is present at HEAD, else absent. The prompt changed when the
   working prompt hash differs from that committed prompt hash. This replaces the map's
   `prompt_hash_at_gen` with the committed head prompt identity.

9. When a crate is declared, build a crate note string to append to every agent task:

        \n\nCRATE GROUPING: this module groups into the shared member crate `{crate_name}`. Write your implementation ONLY to `{crate_name}/src/{module}.rs`. The crate's `{crate_name}/Cargo.toml` and `{crate_name}/src/lib.rs` are written and owned by the toolchain \u{2014} do not create, edit, or delete them.

   where the two leading characters are a real blank line then a blank line (two newlines),
   using the declared crate name for `{crate_name}` and the module for `{module}`; the
   `\u{2014}` between `toolchain` and `do` is a single em dash character (U+2014) that the
   Rust source must express with the escape `\u{2014}`, not a literal byte. When no crate
   is declared there is no crate note.

10. Build the deps gate when the adapter's `workspace_layout` is true and no crate is declared:
    its declared set is the member directory's path-deps from the crate assignment (empty when
    absent); its Cargo.toml path is the target directory joined with the member directory
    joined with `Cargo.toml`. Otherwise there is no deps gate.

11. Take a before snapshot of the target directory hashes with `snapshot_hashes(&target_dir,
    &filter)` and the prior contents with `snapshot_contents(&target_dir, &filter)`, returning
    their `Err` unchanged. Run the attempt loop (described under "The attempt loop") with the
    task plan, the crate note, and the deps gate. When it did not succeed: if it carried a
    gate error, return that string; otherwise return an `Err` with exactly this message:

        code generation failed for module '{module}' ({target}) after {MAX_ATTEMPTS} attempts.

    Keep the successful attempt's agent output.

12. Take an after snapshot with `snapshot_hashes`. Compute the changed set as the sorted
    absolute paths whose after hash differs from the before hash (changed or newly present).

13. When the prompt changed and the changed set is empty, retry once for change: build the base
    task from the task plan (below) with no failure, appending the crate note when present,
    print this line, run the change-required retry (below), then re-snapshot and recompute the
    changed set:

        prompt changed but the agent made no source edits \u{2014} retrying once with an explicit change-required instruction

    indented by two leading spaces; the `\u{2014}` between `edits` and `retrying` is a single
    em dash character (U+2014) that the Rust source must express with the escape `\u{2014}`.
    When the recomputed changed set is non-empty but the retry's tests did not pass, return an
    `Err` with exactly this message:

        code generation failed for module '{module}' ({target}): the change-required retry produced edits but its tests did not pass.

    Replace the agent output with the retry's output.

14. The no-op case holds when the prompt changed and the changed set is (still) empty.

15. Assemble the attributed set. Start with the changed set's paths, each rendered relative to
    `root` by `rel_to`. Then, for this module's target record in the map cache, if present, add
    each of its recorded files that still exists on disk (join with `root`) and is not already
    present. Sort and dedup the list. From it, build two parallel collections, keeping only
    entries whose absolute path (join with `root`) exists: an attributed record carrying the
    absolute path as a string and the target-relative posix path (rendered by `rel_to` from the
    target directory, with platform separators replaced by forward slashes); and a file input
    carrying the root-relative path and the hash (the after snapshot's hash for that absolute
    path when present, else `content_hash` of the file's content read from disk, defaulting to
    empty on read failure). Compute the prompt diff with `compute_prompt_diff(prior_body, body)`
    where `prior_body` is the prior prompt body loaded from the store (below), passed as an
    optional string slice.

16. Build the numbered files (described under "The numbered files") from the attributed records.
    Build the numbered body as `number_lines(&prompt_body_lines(raw).lines)`. Derive the IR
    (below).

17. Compute the change summary: the string `NO CHANGES` when the changed set is empty or the
    numbered-files text is blank after trimming, otherwise a clone of the numbered-files text.

18. When the numbered-files text is blank after trimming (the no-source-files branch):

    a. Derive the machine layer (below), capturing the entries and an optional error.

    b. When the no-op case holds, enforce the no-op (below); a returned `Err` propagates.

    c. Lock the attributed files: for each attributed record, set its absolute path's mode to
       `READONLY_MODE`, returning the I/O error's display on failure.

    d. Record the attribution with `record_attribution` using an `AttributionInput` whose `rel`
       and `module` are the module, whose `prompt_hash` is the prompt hash, whose `target` is
       the target, whose `declared_targets` is the frontmatter's `targets`, and whose `files`
       are the file inputs. Write the machine layer (below). Commit the gen (below) as an
       `audit` gen: an empty code-side change records an `audit` event with `noop` true rather
       than a `gen` event that advances nothing. Print, in this order:

            attributed {count} file(s) to {module}
            attribution: no source files to map; span attribution skipped
            machine layer: {count} entr(ies) -> {path}

       each indented by two leading spaces, where the first `{count}` is the number of file
       inputs, the second `{count}` is the number of machine-layer entries, and `{path}` is
       `rel_to(root, ml_dir.join("{module}{machine_ext}"))`.

    e. Push `module` onto the generated list and continue to the next prompt.

19. Otherwise (the numbered-files text is non-blank), derive the attribution (below). On
    success keep it; on failure: record the module as unattributed with `record_unattributed`
    using an `UnattributedInput` with the same fields as above except `files` is the file
    inputs' root-relative paths; commit a non-advancing failed gen event (below) whose
    `stateAfter` equals its `stateBefore` so authority does not advance past a module left
    unattributed; print this line, then return an `Err`:

            FAILED attribution for '{module}' ({target}); files left unlocked, target marked unattributed

    indented by two leading spaces, and the `Err` is exactly, where `{cause}` is the attribution
    derivation's error string:

        gen failed for module '{module}' ({target}): required prompt attribution could not be derived after {MAX_ATTEMPTS} attempts. The generated files were left unlocked and the target is marked unattributed; re-run 'napl gen {target} --force' after resolving the issue. {cause}

20. Derive the machine layer (below), capturing the entries and an optional error. When the
    no-op case holds, enforce the no-op (below); a returned `Err` propagates.

21. Lock the attributed files as in step 18c. Record the attribution as in step 18d. Write the
    attribution YAML: create the attribution directory, then write `attribution_to_yaml(
    &attribution)` to it joined with `{module}.yaml`. Write the machine layer. Commit the gen
    (below) as a `gen` event with outcome `Ok` that advances authority. Print, in this order:

            attributed {count} file(s) to {module}
            attribution: {mappings} mapping(s) -> {path}

    each indented by two leading spaces, where `{count}` is the number of file inputs,
    `{mappings}` is the number of attribution entries, and `{path}` is `rel_to(root,
    attribution_dir.join("{module}.yaml"))`. Then, when the machine-layer derivation carried an
    error, print:

            warn: machine-layer derivation failed (non-fatal, empty {machine_ext} written): {error}

    otherwise print:

            machine layer: {count} entr(ies) -> {path}

    each indented by two leading spaces, where `{count}` is the number of machine-layer entries
    and `{path}` is `rel_to(root, ml_dir.join("{module}{machine_ext}"))`.

22. Push `module` onto the generated list and continue.

## Loading prior state from the store

The prior prompt body is loaded from the committed store, not from a prompts-at-gen
directory. Read it with `store_reduce::prompt_bytes_at_head(&provider, module)`: on
`Ok(Some(bytes))` interpret the bytes as UTF-8 and use them as the prior body; on `Ok(None)`
(the module is absent from HEAD, a first gen) the prior body is absent; a reducer error is
returned as its context string. This byte-exact head prompt replaces the retired
`.napl/prompts-at-gen/{module}.md` read. There is no separate prior-body file to write: the
prior prompt body of the next gen is the prompt blob this gen commits, so no
`prompts-at-gen` file is written.

The prior attribution loads `std::fs::read_to_string(attribution_dir.join("{module}.yaml"))`,
parses it as YAML into a `serde_yaml::Value`, converts to a `serde_json::Value`, and validates
with `validate_attribution`; it is the resulting `Attribution` only when its `target` equals
the current target, otherwise absent. Any failure yields absent. The attribution YAML stays a
working-tree derived document exactly as before.

## Mode selection

Decide the gen mode from the reducer, not the map. The module's committed head state supplies
the baseline: read it as described under "Reading the committed HEAD state of a module".

- The prior prompt bytes are `store_reduce::prompt_bytes_at_head(&provider, module)`. When they
  are `None` (no prior committed prompt on this module), print
  `full_mode_message(FullModeReason::NoPriorOnDisk)` and yield full mode exactly as the
  pre-store command did when no prior body was on disk.
- Otherwise decide incremental versus full with `store_reduce::bundle_since(&provider, module,
  target, baseline)` where `baseline` is `Some(store_objects::StateRef::State(committed_module_state))`
  from the committed head state. On `BundleMode::Full` (no head state to diff, a first gen for
  this target) yield full mode; on `BundleMode::Diff` yield incremental mode using the returned
  `Bundle`; on `Err(store_reduce::ReduceError::UnsupportedForLegacy)` (the baseline is a migrated
  `unknown` state that cannot be diffed) fall back to full mode. In every full case, yield the
  full task plan; in the incremental case, yield the incremental task plan built from the bundle.

Its owned files are the module's committed target record's files. Decide whether an incremental
gen is possible with `can_incremental(full, the module is present at HEAD, the record's
`unattributed` state, the prior committed prompt is present)` exactly as before, but reading
presence and prior prompt from the committed head state rather than the map. When incremental is
possible and both the prior body and the prior attribution are present:

- Diff the prior body against the current body with `diff_body_lines`. Select the intersecting
  entries with `select_intersecting_entries(&prior_attribution.entries, &diff.changed_old_lines)`.
- Compute the target-relative-to-root string as `rel_to(root, src_dir.join(target))`. Build the
  unlock list with `incremental_unlock_list(&owned_files, &intersecting, &target_rel_to_root)`.
- Print `incremental_mode_message(diff.changed_old_lines.len() + diff.changed_new_lines.len(),
  intersecting.len())` on its own line.
- Build the owned-relative list: each owned file, joined with `root`, rendered relative to the
  target directory by `rel_to`, with platform separators replaced by forward slashes.
- Yield the gen mode `Incremental`, an incremental task plan carrying an `IncrementalTaskInput`
  whose `module` is the module, whose `diff` is the diff's `unified`, whose `intersecting_entries`
  are the selected entries, and whose `owned_files` are the owned-relative list, and the unlock
  list just built.

When incremental is possible but the prior body or attribution is missing, print
`full_mode_message(FullModeReason::NoPriorOnDisk)`. Otherwise, when `full` is set, print
`full_mode_message(FullModeReason::ForcedFull)`; else print
`full_mode_message(FullModeReason::NoPriorGen)`. In every full case, yield the gen mode `Full`,
a full task plan carrying the dependency list, and the owned files as the unlock list. Every
`full_mode_message` and `incremental_mode_message` stdout line is byte-identical to the
pre-store command.

## Building the task

The task text for a plan and an optional failure is `build_agent_task(adapter, frontmatter, body,
&deps, failure)` for a full plan (using the plan's dependency list), or `build_incremental_task(
adapter, frontmatter, body, &input, failure)` for an incremental plan (using the plan's input).

## The attempt loop

Before the first attempt, write this run's in-flight attempt marker (the per-run attempt marker
section below), so a crash anywhere inside the loop leaves a dead-owner in-flight marker the next
run's conversion pass turns into a queryable interrupted event.

Track an optional failure string (initially none), the last agent output (initially empty), an
optional gate error (initially none), and the accumulating diagnostics list (initially empty). For
each attempt from one through `MAX_ATTEMPTS`:

1. Print, indented by two leading spaces:

        attempt {attempt}/{MAX_ATTEMPTS}: running coding agent

2. Build the task from the plan and the current failure, appending the crate note when present.
   Run `run_agent(&task, &target_dir, &adapter.agent_tools)`, returning its `Err` string unchanged.
   Keep its output as the last output.

3. Run the test command: `run_command(cmd.command, &cmd.args, &target_dir)` where `cmd` is
   `adapter.test_command(&target_dir.to_string_lossy())`. When its code is zero:

   - When there is a deps gate and it reports an error (below): print the following line, set the
     gate error and the failure to that error, and continue to the next attempt:

            attempt {attempt}/{MAX_ATTEMPTS}: undeclared sibling dependency in Cargo.toml

     indented by two leading spaces.
   - Otherwise print the following line and succeed with the last output and no gate error:

            attempt {attempt}/{MAX_ATTEMPTS}: tests passed

     indented by two leading spaces.

4. When its code is non-zero: clear the gate error, set the failure to the command's output, append
   this attempt's captured diagnostic to the accumulating diagnostics list and rewrite the in-flight
   attempt marker with the updated list (the per-run attempt marker section), print the following
   line, and continue:

        attempt {attempt}/{MAX_ATTEMPTS}: tests failed

   indented by two leading spaces.

After the loop without success, report failure carrying the last output and the last gate error.

### The deps gate error

Read the gate's Cargo.toml path with `std::fs::read_to_string`, defaulting to empty on failure.
Extract its path-dependency crate names: scan the lines, tracking whether the current section is a
dependency table (a line that trims to something starting with `[` sets the section; it counts as a
dependency table only when it trims exactly to `[dependencies]` or exactly to `[dev-dependencies]`,
so a sibling path dependency declared under either table is policed, not just the runtime one);
within such a section, for each non-empty line that does not start with `#`, split on the first `=`;
when the value (left-trimmed) starts with `{` and contains `path`, take the trimmed name. Sort and
dedup the names. Then, for each such crate name not present in the gate's declared set, the gate
error is exactly this (report the first):

        gen failed for module '{module}' ({target}): the generated Cargo.toml declares a path dependency on the sibling crate '{dep}', which is not declared in the prompt's `deps:` frontmatter \u{2014} declare it in `deps:` or remove the dependency.

The `\u{2014}` between `frontmatter` and `declare` is a single em dash character (U+2014)
that the Rust source must express with the escape `\u{2014}`. When every path-dependency
crate is declared, there is no gate error.

## The change-required retry

Print nothing here beyond the caller's line. Run `run_agent(&build_change_required_retry(base_task),
&target_dir, &adapter.agent_tools)`, returning its `Err` string unchanged, and keep its output. Run
the test command as in the attempt loop. Yield the output and whether the test command's code was
zero.

## Deriving the IR

When the numbered-files text is blank after trimming, do nothing and succeed. Otherwise, for each
attempt from one through two:

- The system prompt is `IR_DERIVATION_SYSTEM` on the first attempt, and `IR_DERIVATION_SYSTEM`
  concatenated with `YAML_STRICTNESS` on the second. The user prompt is `build_ir_derivation_user(
  module, body, numbered_files_text)`.
- Call `complete(&system, &user)`. On success, extract the YAML with `extract_yaml`, parse it to a
  `serde_json::Value` (via `serde_yaml` then `serde_json`); when it is not a JSON object, replace it
  with an empty object; insert the module name under the key `module`; validate with `validate_ir`.
  On full success, write `ir_to_yaml(&ir)` to `ir_dir.join("{module}.yaml")` (returning the I/O
  error's display on write failure) and succeed. On any failure in this attempt, keep the error
  message (a `complete` error is its string; a parse or validation error is its `to_string`).

After two failed attempts, print the following line, indented by two leading spaces, and succeed
(IR is best-effort), where `{error}` is the last error:

        warn: IR derivation for '{module}' failed (best-effort, IR skipped, gen continues): {error}

## Deriving the attribution

Track the last error (initially empty) and the last output (initially empty). For each attempt from
one through `MAX_ATTEMPTS`:

- The repair suffix is empty on the first attempt, else `build_attribution_repair(&last_output,
  &last_error)`. The system prompt is `ATTRIBUTION_SYSTEM` on the first attempt, else
  `ATTRIBUTION_SYSTEM` concatenated with `YAML_STRICTNESS`. The user prompt is
  `build_attribution_user(module, numbered_body, numbered_files_text)` concatenated with the repair
  suffix.
- Call `complete(&system, &user)`. On success, set the last output to the response, then try to:
  extract the YAML with `extract_yaml`, parse to a `serde_json::Value`, parse the entries with
  `parse_attribution_entries` (its error is its `to_string`), build an `Attribution { module,
  target, entries }`, and gate it with `assert_attribution_sane(&attribution, &numbered_files_labels)`.
  On success, print the following line and return the attribution:

        attribution attempt {attempt}/{MAX_ATTEMPTS}: {mappings} mapping(s) valid

  indented by two leading spaces, where `{mappings}` is the number of entries. On failure in the try,
  print the following line and set the last error to that message:

        attribution attempt {attempt}/{MAX_ATTEMPTS} failed: {message}

  indented by two leading spaces.
- On a `complete` error, print the same "failed" line with the error's string as `{message}`,
  indented by two leading spaces, and set the last error to it.

After `MAX_ATTEMPTS` failures, fail with exactly this message, where `{error}` is the last error:

        attribution derivation failed for module '{module}' ({target}) after {MAX_ATTEMPTS} attempts; last validation error: {error}

## Deriving the machine layer

Deriving is attempted and any failure is captured rather than propagated: yield the entries and an
optional error (the entries empty and the error present on failure). For each attempt from one
through two:

- The system prompt is `ML_DERIVATION_SYSTEM` on the first attempt, else `ML_DERIVATION_SYSTEM`
  concatenated with `YAML_STRICTNESS`. The user prompt is `build_ml_derivation_user(module,
  numbered_body, change_summary, agent_output)`.
- Call `complete(&system, &user)`. On success, extract the YAML with `extract_yaml`, parse to a
  `serde_json::Value`, parse the entries with `parse_ml_entries` (its error is its `to_string`), then
  validate an empty-entries machine layer with `validate_ml` over a JSON object carrying the module,
  the target, and an empty `entries` array (its error is its `to_string`); on full success print the
  following line and succeed with the entries:

        machine-layer attempt {attempt}/2: {count} entr(ies) valid

  indented by two leading spaces, where `{count}` is the number of entries. On any failure this
  attempt, print the following line and keep the error:

        machine-layer attempt {attempt}/2 failed: {message}

  indented by two leading spaces.

After two failures the derivation error is exactly this, where `{error}` is the last error:

        machine-layer derivation failed for module '{module}' ({target}) after 2 attempts: {error}

## Writing the machine layer

Create the machine-layer directory. Build an `Ml { module, target, entries }` from the derived
entries and write `ml_to_yaml(&ml)` to `ml_dir.join("{module}{machine_ext}")`, returning the I/O
error's display on failure.

## Enforcing the no-op

Given the derived machine-layer entries and the optional derivation error: a genuine no-op holds
when there is no error and any entry's `kind` is `MlKind::NoOp`. When it holds, print the following
line, indented by two leading spaces, and succeed (the module stays clean):

        no-op: prompt changed but the agent produced no edits; the machine layer recorded a no-op note (module stays clean, squiggle surfaces)

Otherwise: when the entries are non-empty, write the machine layer (above). The failure reason is
`the machine-layer derivation failed ({error})` when there was a derivation error, otherwise exactly:

        the machine layer produced no "no-op" entry explaining why nothing changed

Print the following line, indented by two leading spaces, then fail:

        FAILED no-op check for '{module}' ({target}); module left stale, promptHashAtGen not updated

and the failure is exactly this message, where `{reason}` is the reason just built:

        gen failed for module '{module}' ({target}): the prompt changed but the coding agent made no source edits, and {reason}. The requested change was NOT applied and the module is left stale; refine the prompt and re-run 'napl gen {target} --module {module} --force'.

## The per-run attempt marker

Every fallible agent run for a module is bracketed by a durable in-flight attempt marker so a crash
becomes a queryable interrupted event rather than anonymous litter. The marker's key is a per-attempt
id, module-scoped and unique per attempt, formed as `batch_id`, the module name, and the target joined
by a single `-`, that is the string `format!("{batch_id}-{module}-{target}")`. Call it the attempt id.
It is unique per module-and-target commit within one sweep (one batch id names the sweep, each module
gens once per target), so no two modules ever key the same attempt marker, and it is stable across the
run's retries so every retry rewrites the one marker rather than orphaning a new one. The attempt id
is never the batch id, and the batch id is never an attempt marker key.

Before the first attempt of a module's agent run, write the in-flight marker with
`store_io::write_attempt_marker(store_root, &attempt_id, &store_txn_core::AttemptMarker { attempt_id:
attempt_id.clone(), diagnostics: the accumulating diagnostics list (initially empty), module:
module.into(), operation: "agent-run".into(), state: store_txn_core::AttemptState::InFlight, target:
Some(target.into()) })`. The marker names no owner lock of its own: this run holds the single global
gen lock that serializes gens, and the conversion pass runs only at startup under that lock before the
body writes any marker, so a marker left on disk after this run releases the gen lock has no live owner
lock at `locks/<attempt id>.lock` and is surfaced dead. As failed retries accumulate diagnostics, the
marker is rewritten in place through `write_attempt_marker` (the one marker the transaction
deliberately replaces atomically), so the diagnostics durable on disk are exactly what the run captured
before a crash.

The event this run commits carries `attemptId` equal to this attempt id, and the accepted gen event's
`diagnostics` list is the same accumulating diagnostics list the marker carried, so the committed event
and its pre-crash marker agree by construction. After the commit lands and installs, delete the marker
with `store_io::delete_attempt_marker(store_root, &attempt_id)`; the delete is idempotent, so a crash
between the event's commit and this delete leaves an in-flight marker whose attempt id already names a
committed event, which the conversion pass's idempotency guard resolves to `SkipDuplicate` and cleans
up without a duplicate. A crashed run that never reached its commit leaves an in-flight marker with no
matching event, which the conversion pass turns into an interrupted event.

## The commit critical section

An accepted gen, a non-advancing failed gen, an `audit` no-op gen, a `reconcile`, and a `move` heal
each commit through one critical section, exposed as the module's single public commit entry so the
reconcile and healing shells drive the very same protocol this module drives internally. There is no
`store_io` helper that commits a gen, so this module orchestrates the whole sequence. It never writes a
store file by hand and never re-derives a canonical byte string a store module owns. The owner token
throughout is `batch_id`.

Expose a public enum `EventCommit` (deriving `Debug`, `Clone`) naming what one commit records, with
these variants: `Gen(GenCommit)` for a code-generation event (advancing `Ok` or non-advancing `Failed`
or `Interrupted`), `Derivation(DerivationCommit)` for an IR, machine-layer, or attribution derivation
event, `Audit(AuditCommit)` for an `audit` no-op event, `Move { module: String, target: String,
healed_tree: store_tree::BuiltTree, context: String }` for a relocation heal (exactly the
`healing_io::MoveCommit` fields, adapted by the CLI-built `commit_move` closure), and `Reconcile {
module: String, target: String, prompt_file: String, accepted_files: Vec<(String, String)>,
drift_summary: String, amended_prompt: String }` for a drift reconcile (mirroring the reconcile shell's
`ReconcileCommit` fields, with the mapping built by the CLI glue's `commit_reconcile` closure; this module never imports the reconcile shell crate). The
`Gen`, `Derivation`, and `Audit` variant input structs (`GenCommit`, `DerivationCommit`, `AuditCommit`)
are this module's own and carry the module, the target, the built state artifacts that variant's event
publishes, and that variant's payload fields (for a `Gen`: the built prompt blob, block index,
generated tree, attribution, mapl and ir blobs, and task-bundle blob for an advancing gen, together
with the selected `GenMode`, the `GenOutcome`, the attempt count, the diagnostics list, and the attempt
id; a non-advancing `Gen` names no new state artifacts).

Expose the public commit entry `commit_event<P: store_reduce::ObjectProvider>(store_root:
&std::path::Path, live_tree: &std::path::Path, provider: &P, batch_id: &str, engine: &str, now: &dyn
Fn() -> String, commit: &EventCommit) -> Result<u64, String>`, which runs the critical section below
for the given `EventCommit` and returns the ordinal the commit allocated. This is the one pinned commit
signature the downstream seams discharge: the CLI builds `healing_io`'s `commit_move: &dyn
Fn(&MoveCommit) -> Result<u64, String>` and `cmd_reconcile_io`'s `commit_reconcile: &dyn
Fn(&ReconcileCommit) -> Result<u64, String>` as closures that capture the store root, the live tree,
the provider, the batch id, the engine, and the clock and map their own commit struct's fields onto
`EventCommit::Move { .. }` and `EventCommit::Reconcile { .. }` respectively before calling
`commit_event`. This module's own per-prompt loop, its heal step, its derivation steps, its `audit`
no-op, and its interrupted-event conversion each build the matching `EventCommit` variant and call
`commit_event`, so there is exactly one commit implementation. The sequence `commit_event` runs, per
module:

1. Build and publish the content objects the new state names, each with
   `store_io::publish_object(store_root, kind, payload, batch_id)` returning the object name. For an
   advancing `gen` these are: the prompt blob (`store_hash::ObjectKind::Blob`, payload the raw prompt
   bytes), the block index (built and validated through `store_blocks`), the generated tree and its
   subtrees (built and validated through `store_tree`), the attribution blob, the mapl and ir blobs,
   and the task-bundle blob. Each JSON object's payload is the canonical JSON of its validated value,
   obtained through the owning module's builder and validator and `store_hash::canonical_json`, never
   spelled by hand. `publish_object` is idempotent by content and loud on a hash mismatch, so a
   re-run republishes identical objects harmlessly. For a non-advancing failed gen, an `audit` no-op,
   an interrupted event, or a `move`, only the objects that state actually names are published, and a
   non-advancing commit whose module-state is unchanged publishes no new state objects.

2. Build and publish the new `store_objects::ModuleState` for the module, referencing those object
   names (mapl and ir at the module level, generatedTree and attribution per target), validated with
   `store_objects::validate_module_state` and published as `store_hash::ObjectKind::ModuleState`. For
   a non-advancing commit the module-state is the committed head module-state unchanged, so this step
   republishes the same name or is skipped.

3. Determine `stateBefore` and `stateAfter` per the state-before rule (below), reading the committed
   head state directly from the HEAD snapshot.

4. Allocate the ordinal as the HEAD snapshot's `seq` plus one, or one when there is no HEAD snapshot
   at all. The ordinal is allocated here, inside the critical section, never from a retired
   next-gen counter.

5. Build and publish the `store_objects::Event` for this commit: its `parents` are the module's
   committed head event name when the module is present and its `event_head` is not `GENESIS`, else
   the empty list; its `module` is the module, its `target` the target for a target-scoped event and
   absent otherwise, its `ordinal` the allocated ordinal, its `timestamp` `now()`, its `engine`
   `engine`, its `attemptId` the id of the attempt this commit records (below), its `state_before`
   and `state_after` per the rule, and its `payload` the kind-specific fields (a `Gen` with the
   selected `GenMode`, the `GenOutcome`, the attempt count, the task-bundle name, and the
   `diagnostics` list; a `Derivation`; an `Audit` with `noop` true; a `Reconcile`; or a `Move`). Set
   the event's `provenance` explicitly to `None` in this flow: the injected `run_agent` and `complete`
   seams return only strings tonight and surface no token usage or wall-clock, so no real
   `store_objects::Provenance` is captured, and the amended event schema skips a `None` provenance from
   its canonical bytes, so an explicit `None` is the honest value and leaves the published event bytes
   unchanged. Capturing real usage into `Provenance` is a follow-up that waits on the engine adapters
   surfacing usage, not this protocol. Validate it with `store_objects::validate_event` and publish it
   as `store_hash::ObjectKind::Event`; its name is `store_objects::event_object_name`.

6. Build and publish the new `store_objects::Snapshot`: its `parents` are the prior HEAD snapshot
   name when a HEAD exists, else `[GENESIS]`; its `seq` is the allocated ordinal; its `root` is the
   prior snapshot's root with this module's `RootEntry` updated to `{ module_state: the new (or
   unchanged) module-state name, event_head: the new event name }`. Validate with
   `store_objects::validate_snapshot` and publish as `store_hash::ObjectKind::Snapshot`; its name is
   `store_objects::snapshot_object_name`.

7. Write the commit marker before moving HEAD, honoring the deliberate pre-HEAD window:
   `store_io::write_commit_marker(store_root, &store_txn_core::CommitMarker { domain: module.into(),
   owner: batch_id.into(), snapshot: the new snapshot name, steps: store_txn_core::plan_install_steps(
   &tree_diff) })`, where `tree_diff` is the `store_tree::diff_trees` of the prior installed tree
   against the new tree. The commit marker is no-replace and idempotent; a differing marker at the
   same snapshot is a loud `store_io::StoreIoError::Integrity`.

8. Move HEAD with `store_io::compare_and_set_head(store_root, expected, next)` where `expected` is
   `Some(prior HEAD snapshot name)` or `None` for a first-ever HEAD, and `next` is the new snapshot
   name. A `store_io::StoreIoError::HeadConflict` means another writer won the race; the gen lock
   serializes same-module writers, so a conflict is a loud failure path returned as its context
   string. No partial publish is left behind: the published objects are content-addressed and
   harmless, and recovery and the janitor collect the orphaned marker and objects.

9. Install with `store_io::install_to_head(store_root, root)`, which materializes HEAD into the live
   tree behind the durable installed stamp (stamp-last) and, as part of the install plan, reinstalls
   the snapshot-wide `map.json` view; then delete the commit marker with
   `store_io::delete_commit_marker(store_root, &new snapshot name)`, the idempotent cleanup primitive,
   so this module still writes and removes no store file by hand. Recovery makes this idempotent, so a
   crash between the HEAD move and the install is repaired at the next startup, and a crash between the
   install and the marker delete is repaired by rerunning the idempotent delete.

After a successful commit, print the commit-recording line described under "Recording the commit".

### The state-before rule

`stateBefore` is the module's committed module-state at HEAD at commit time, read directly from the
HEAD snapshot's root entry for the module; it is absent when the module is unborn (absent from the
HEAD root). `stateAfter` is the new module-state name for an advancing `Ok` gen, and equals
`stateBefore` for a non-advancing event (a `Failed` or `Interrupted` gen or derivation): both equal,
or both absent for an unborn module's first-ever non-advancing gen. This is exactly the non-advancing
outcome rule `store_objects::validate_event` enforces, so a non-advancing commit whose states differ
is rejected before publication.

### The attempt id this commit records

Every event this protocol publishes carries an `attemptId`. For a normal gen commit it is the per-run
attempt id the per-run attempt marker section pins, `format!("{batch_id}-{module}-{target}")`, the same
id that keyed the in-flight marker this run wrote for its own fallible agent run, so the committed event
and its pre-crash marker name the same attempt. For an interrupted event recorded by the conversion
pass it is the surfaced marker's `attempt_id` carried verbatim. A `Derivation` or `Audit` commit
carries the same per-run attempt id for the fallible step it records. The idempotency guard (below)
reads this field to decide whether an event already records a given attempt, so it is never omitted
from an event this protocol publishes.

## Recording the commit

After a commit lands, print the following line, indented by two leading spaces, where `{gen}` is the
allocated ordinal, `{count}` is the number of file changes the commit's tree diff carries, and
`{path}` is `rel_to(root, store_root)`:

        journal: gen #{gen} recorded ({count} file patch(es)) -> {path}

The line's format string is preserved verbatim from the pre-store command, reading `{gen}` from the
allocated ordinal so the printed gen number is unchanged. The `{path}` value is `rel_to(root,
store_root)`, which resolves to exactly `.napl/store`, so the trailing token of the line reads `->
.napl/store` where the pre-store command read `-> .napl/journal.jsonl`. That path suffix is the one
sanctioned observable delta this line carries and it is pinned here now, not deferred: the goldens that
pin the trailing path are updated to `.napl/store` at the Phase C5 landing, and every other byte of the
line, including the literal `journal: gen #` prefix, the `recorded`, and the `file patch(es)` suffix,
is unchanged so the stdout stays byte-identical to the pre-store command save for that pinned
`.napl/store` suffix.

## Attempt-marker to interrupted-event conversion

A dead writer's in-flight attempt marker becomes a real, queryable interrupted event, recorded
through the same commit critical section, exactly once. `store_io::surface_attempt_markers` enumerates
the store's attempt markers with each owner's liveness verdict but never fabricates the event itself;
this module performs the positive assembly. This pass runs at startup, after `store_io::recover`,
before the locked body writes anything new. Call `store_io::surface_attempt_markers(store_root,
this_host, is_alive)`, returning its `Err` context string unchanged, and for each returned
`SurfacedAttempt` whose `owner_live` is `false` (a live or foreign-host owner's marker has `owner_live`
`true` and is left untouched, so a running or foreign writer's in-flight marker is never converted),
reading the marker's fields from the surfaced record's `marker` and its key from the record's
`owner_token`:

1. Decide the disposition with `store_txn_core::attempt_disposition(marker.state, event_exists)`,
   where `event_exists` is whether the module's committed event chain already carries an event whose
   `attemptId` equals this marker's `attemptId` (walk the module's event chain from its committed head
   event backward through first parents, comparing each event's `attemptId`; the reducer's committed
   view supplies the chain). A `Completed` marker yields `NoEventCompleted`; an in-flight marker whose
   attempt id already names an event yields `SkipDuplicate`; an in-flight marker with no such event
   yields `EmitInterrupted`.

2. On `NoEventCompleted`: publish no event; delete the marker with
   `store_io::delete_attempt_marker(store_root, &surfaced.owner_token)` and finish. A completed record
   names a finished operation and never fabricates an interruption.

3. On `SkipDuplicate`: publish no second event; delete the marker with
   `store_io::delete_attempt_marker(store_root, &surfaced.owner_token)` and finish. A crash between an
   interrupted event's commit and the marker's deletion must never fabricate a duplicate, and the
   attempt-id walk makes the conversion idempotent.

4. On `EmitInterrupted`: build the interrupted event's `EventCommit` (a `Gen` for an `agent-run` or
   open-set operation, a `Derivation` for a `derivation:`-prefixed operation, per the interrupted-event
   kind rule below) and commit it through `commit_event`, then delete the marker with
   `store_io::delete_attempt_marker(store_root, &surfaced.owner_token)`. The interrupted event is
   non-advancing (`stateAfter` equals
   `stateBefore`, both the module's committed head module-state, or both absent for an unborn module),
   its `ordinal` allocated in the critical section, its `attemptId` the marker's attempt id verbatim,
   its `timestamp` `now()`, its `engine` `engine`, its `target` the marker's target when present and
   absent otherwise, and its kind and fields selected from the marker's operation by the
   interrupted-event kind rule (below). Its `taskBundle`, when the kind is `gen`, is `NO_BUNDLE`, its
   `mode` is `GenMode::Full`, and its attempt count is one, because a dead attempt captured no bundle,
   no mode, and completed no counted retry cycle. Its `diagnostics` is the marker's `diagnostics` list
   carried over, with, for the open-set fallback only, the verbatim operation string appended as a
   trailing entry (below). Validate it with `store_objects::validate_event` and publish it exactly as
   any other event this protocol commits.

### The interrupted-event kind rule

The marker's `operation` selects the interrupted event's kind by this total mapping, an open set:

- `agent-run` selects a `gen` event. Its `diagnostics` is the marker's `diagnostics` list carried
  over verbatim, and no operation token is appended.
- an operation beginning `derivation:` selects a `derivation` event whose `derivation` field is the
  operation with the `derivation:` prefix stripped (so `derivation:mapl` derives `mapl` and
  `derivation:ir` derives `ir`), whose `outcome` is `Interrupted`, whose `attempts` is one, whose
  `error` is the empty string, and whose new `diagnostics` list is the marker's `diagnostics` carried
  over verbatim; its pre-existing singular `diagnostic` field is absent (this protocol uses the plural
  list). No operation token is appended.
- any other operation value selects a `gen` event, and the verbatim operation string is preserved by
  appending it as a trailing entry to the event's `diagnostics` list after the marker's own
  diagnostics, so no data is lost and the conversion never fails the commit. The mapping is total:
  every operation string converts, and an unrecognized operation never aborts a recovery.

## The numbered files

Yield a text and a labels list. Track a count starting at zero. For each attributed record, in order:
stop once the count reaches the maximum attribution file count (twenty-four). Skip a record whose
target-relative path is not `is_source_file`. Read its content, skipping on a read failure. Take at
most the first five hundred lines with `split_body_lines`. Append to the blocks a string that is
`=== FILE: {rel} ===` then a newline then `number_lines(&lines)`, where `{rel}` is the target-relative
path; append that same path to the labels; increment the count. The text is the blocks joined with a
blank line between them (two newlines).

## The workspace manifest

When the adapter's `workspace_layout` is false, do nothing. Otherwise the members are the immediate
subdirectories of the target directory that contain a `Cargo.toml` file (from `std::fs::read_dir`,
each directory entry whose type is a directory and whose `Cargo.toml` is a file), plus the current
module when one is given and not already present; sort and dedup them. Write
`workspace_manifest_toml(&members)` to the target directory joined with `Cargo.toml`, returning the
I/O error's display on failure.

## The declared crate

Given a crate name, the current module, and the crate's path-deps: the crate directory is the target
directory joined with the crate name, and its source directory is that joined with `src`; create the
source directory (and parents). The modules are every `*.rs` stem in the source directory other than
`lib`, plus the current module when not already present; sort and dedup. Write to `src/lib.rs` one
`pub mod {module};` line per module (each ending in a newline). Build the manifest as `[package]` then
`name = "{crate_name}"` then `version = "0.1.0"` then `edition = "2021"`, a blank line, `[dependencies]`,
then for each path-dep (sorted and deduped) a line `{dep} = { path = "../{dep}" }`; write it to the
crate directory joined with `Cargo.toml`. Use `write` for both files, returning the I/O error's display
on failure. These two files, `src/lib.rs` and `Cargo.toml`, are toolchain-owned generated source and
must end every gen locked read-only, exactly like the module sources the agent writes: before writing
each of them, when it already exists on disk, restore it to `WRITABLE_MODE` first (ignore any failure)
so the truncating write can proceed over a previously locked file; after writing each, set its mode to
`READONLY_MODE`, returning the I/O error's display on failure. A grouped crate's `lib.rs` and
`Cargo.toml` therefore never linger at `WRITABLE_MODE` once a gen completes, and a later re-run that
rewrites them unlocks, rewrites, then re-locks rather than leaving them silently unlocked at
`WRITABLE_MODE`.

## The crate assignment

From the discovered prompt files and the target, build the module-to-crate map and the per-crate merged
sibling path-dependency sets. For each prompt file: read it (skip on failure), parse its frontmatter
(skip on failure), skip it when its `targets` does not contain the target; its module maps to its
`declared_crate` when present, else to the module itself; record the module's declared dependency list
(the frontmatter's `deps`). Then, for each module and its crate, for each of that module's declared
deps, map the dep to its crate (the dep's own crate when it is a known module, else the dep name); when
that dep-crate differs from the module's crate, add it to that crate's dependency set. Yield the
per-crate dependency sets (keyed by crate name, each a sorted set of sibling crate names).

## Fixtures the tests pin

This module's testable surface splits into the pure interrupted-event kind mapping and the disk-backed
conversion cases. The kind-mapping cases hand the mapping an operation string and assert the selected
kind and, where relevant, the derived name or the preserved operation, exactly as the interrupted-event
kind rule fixes them.

The conversion fixtures each build a fresh temporary store root, publish the objects the case names,
write the dead-owner attempt marker and its owner lock, run the attempt-marker conversion pass, and
assert the pinned observable. Each attempt marker is keyed under `attempts/` by its own attempt id (the
literal `att-0001`, `att-0002`, `att-0007`, or `att-0009` the case names), and its owner lock is the
file `locks/<that attempt id>.lock`, so `surface_attempt_markers` judges the owner's liveness by the
lock keyed under the same token it returns; `batch_id` is the transaction owner the conversion commit
publishes under, never the attempt marker's key. No fixture reads a wall clock or draws a random value:
`now` is the fixed clock returning `2026-07-25T00:00:00Z`, `engine` is the fixed identifier `opus`,
`batch_id` is a fixed owner token, the process-liveness probe is a fixed predicate the case supplies,
and every hash is a pinned literal. Reused constants are the sixty-four-character single-repeated-digit hashes and the
committed objects the store corpus already fixes: `MS_SEED` names the module-state
`e4351cea324d75b2362a7321008ddc4d9b98b0ea13f57650445dab61bb0aa272` (the working-file-seeded module-state
the migration corpus pins), `EV_HEAD` names the event
`dc807c63cc0b542fde0132415814a66183931ce2b7334662dc8fb3810948ae9f` (the committed gen event the
store_objects corpus pins), `DIAG` is the diagnostic blob hash of sixty-four `3` characters, `NO_BUNDLE`
and `GENESIS` are each sixty-four `0` characters. Every pinned interrupted-event object name and envelope
byte string below is the exact value the reference computation `phase-c-amendment-ref.py` pins, the
store_objects canonical event serialization of the built event and the SHA-256 name of its envelope.

Each conversion fixture except FX_IDEMPOTENT builds its HEAD as a snapshot at `seq` 5 whose root maps
the module to a `RootEntry` naming `MS_SEED` as its `moduleState` and, unless stated otherwise,
`EV_HEAD` as its `eventHead`, and sets the `INSTALLED` stamp equal to that same HEAD snapshot so a
non-advancing commit's install diff is empty and materializes no payload objects. The ordinal the
conversion allocates is therefore `seq` 5 plus one, which is `6`, and the interrupted event's
`stateBefore` and `stateAfter` are both `MS_SEED` and its `parents` are `[EV_HEAD]`, which is why every
committed-module fixture that emits an event pins ordinal `6` and parents `[EV_HEAD]`. FX_IDEMPOTENT is
the one exception: because its head event is itself the ordinal-`6` interrupted event, its HEAD is a
committed `seq` 6 snapshot (below), so its state is internally consistent.

- **FX_GEN**: HEAD as above for module `greeting`. The dead-owner attempt marker is an in-flight
  `store_txn_core::AttemptMarker` with attempt id `att-0001`, operation `agent-run`, target `rust`, and
  `diagnostics` holding the single hash `DIAG`, its owner lock naming a pid the probe reports dead on
  `this_host`. The conversion publishes the interrupted gen event whose envelope bytes are exactly
  `napl-store event v1 614\n` followed by its canonical bytes and whose object name is
  `312cbc9d3dc92b2c95a5da425f2e24ec52c899e0b84b99bafe728d3db720c5ac`, then deletes the attempt marker.
- **FX_DERIV**: HEAD as above for module `greeting`. The dead-owner attempt marker is an in-flight
  marker with attempt id `att-0002`, operation `derivation:mapl`, no target, and `diagnostics` holding
  the single hash `DIAG`. The conversion publishes the interrupted derivation event whose envelope bytes
  are exactly `napl-store event v1 542\n` followed by its canonical bytes and whose object name is
  `2598591d08063a8ea399a9afddb9e70708b669fbc695c8015040545826af91e3`. The event omits `target` (the
  marker had none) and omits the singular `diagnostic` field, carrying only the plural `diagnostics`.
- **FX_COMPLETED**: HEAD as above for module `greeting`. The dead-owner attempt marker is a `Completed`
  marker with attempt id `att-0001`, operation `agent-run`, target `rust`. `attempt_disposition` returns
  `NoEventCompleted`; the conversion publishes no event and deletes the marker.
- **FX_IDEMPOTENT**: a committed store where the FX_GEN interrupted event has already landed. Its HEAD
  is a `seq` 6 snapshot whose parent is the `seq` 5 base snapshot above and whose `greeting` `RootEntry`
  names `MS_SEED` as its `moduleState` and the FX_GEN interrupted gen event (the ordinal-`6` event
  carrying `attemptId` `att-0001`, object name
  `312cbc9d3dc92b2c95a5da425f2e24ec52c899e0b84b99bafe728d3db720c5ac`, published into the store) as its
  `eventHead`, with the `INSTALLED` stamp equal to that `seq` 6 HEAD. This is a genuinely committed
  snapshot at sequence 6, so the head event's ordinal `6` and the snapshot's `seq` agree. The dead-owner
  in-flight `agent-run` marker with attempt id `att-0001` therefore finds its attempt id already recorded
  in the module's committed event chain, so `attempt_disposition` returns `SkipDuplicate`; the conversion
  publishes no second event and deletes the marker.
- **FX_LIVE**: HEAD as above for module `greeting`. The in-flight `agent-run` marker with attempt id
  `att-0001` has an owner lock the probe reports alive on `this_host`, so `store_io::surface_attempt_markers`
  returns it with `owner_live` `true`; the conversion skips every `owner_live` `true` entry, so it
  publishes no event and leaves the marker in place.
- **FX_UNBORN**: HEAD is a snapshot at `seq` 5 whose root contains other modules but not `newmod`, so
  `newmod` is unborn. The dead-owner in-flight `agent-run` marker has attempt id `att-0009`, operation
  `agent-run`, module `newmod`, target `rust`, and empty `diagnostics`. The conversion publishes the
  interrupted gen event whose envelope bytes are exactly `napl-store event v1 302\n` followed by its
  canonical bytes and whose object name is
  `40e99bde4fcd4162aaaa3988a050cfb857d85e39fec1576ceecebef5d9c68dee`. The event omits `stateBefore`,
  `stateAfter`, and `diagnostics`, and its `parents` is the empty list, proving the both-absent
  unborn-module form.
- **FX_FALLBACK**: HEAD as above for module `greeting`. The dead-owner in-flight marker has attempt id
  `att-0007`, an operation that is neither `agent-run` nor `derivation:`-prefixed, the literal
  `vendor-sync`, target `rust`, and `diagnostics` holding the single hash `DIAG`. The conversion selects
  a `gen` event and appends the verbatim operation `vendor-sync` as the trailing `diagnostics` entry
  after `DIAG`, publishing the interrupted gen event whose envelope bytes are exactly
  `napl-store event v1 628\n` followed by its canonical bytes and whose object name is
  `c3c53a9cfd3602d850a4c1362c90e654b91168ab7e7b1da56db3af57fedd38e2`.

## Test and code discipline

The frontmatter test suite is a contract, not a sketch. Each case in it is realized by its own
dedicated test function that exercises only that case, so the number of dedicated tests is at least the
number of frontmatter cases. Never fold two or more cases into one shared test, and a single test that
loops over a table of inputs never counts as the dedicated test any of those inputs requires: such a
combined test may exist only as an extra. Cases that differ only in their input or in the property
asserted are still distinct cases, each owed its own dedicated test.

Enumerate the case families by name, each owed its own dedicated verbatim test. The kind-mapping cases:
the `agent-run` gen case, the `derivation:mapl` derivation case (asserting the derived name `mapl`), the
`derivation:ir` derivation case (asserting the derived name `ir`), and the unknown-operation
`vendor-sync` gen case (asserting the preserved operation), each its own test, and the two derivation
cases never discharge one another and never discharge the gen cases. The conversion cases: FX_GEN's
envelope-bytes case and FX_GEN's object-name case and FX_GEN's marker-deleted case are three distinct
tests over one fixture asserting three observables and none discharges another; FX_DERIV's envelope-bytes
case and FX_DERIV's object-name case are two distinct tests; FX_COMPLETED's no-event-and-cleanup case;
FX_IDEMPOTENT's no-second-event-and-cleanup case; FX_LIVE's left-intact case; FX_UNBORN's envelope-bytes
case and FX_UNBORN's object-name case are two distinct tests; and FX_FALLBACK's envelope-bytes case and
FX_FALLBACK's object-name case are two distinct tests.

Inside a case's dedicated test, build exactly the store the case names, byte for byte, run exactly the
conversion the case names, and assert its pinned observable verbatim: no shorter or more convenient
stand-in, no re-derivation of a value the case pins as a literal, and no weakening of a pinned equality
into an `is_ok`, inequality-only, or recomputed check. Where a case pins envelope bytes, read the
published event object's bytes back from the store and compare to the full literal, never a prefix; where
a case pins an object name, obtain it from the publish return or from `store_objects::event_object_name`
over the built event and compare to the literal. The interrupted event's envelope bytes come from
`store_objects` canonical event serialization and pass `store_objects::validate_event`; they are never
hand-spelled, and the test builds the event through the `store_objects` `Event` and `EventPayload`
builders and lets `store_hash` frame and name it, exactly as the reference script recomputes it.

The named-substitution prohibitions for this module's confusable tokens are strict. Never emit a `gen`
event where a case pins a `derivation` event or the reverse; never `Interrupted` where a case pins `Ok`
or `Failed`, nor `Ok` where a case pins `Interrupted`; never advance authority (a differing
`stateAfter`) where a case pins a non-advancing interrupted event whose `stateAfter` equals its
`stateBefore`; never omit the `attemptId` a case pins nor emit a different attempt id; never write the
singular `diagnostic` field where a case pins the plural `diagnostics` list; never drop the marker's
diagnostics from the carried-over list; never append the operation token for an `agent-run` or a
`derivation:` operation where only the open-set fallback appends it; never key the ordinal off a retired
counter where a case pins the ordinal allocated as HEAD `seq` plus one; and never fabricate a private
sentinel file in place of a real committed event. FX_COMPLETED asserts no event and a deleted marker and
never an emitted interrupted event; FX_IDEMPOTENT asserts no second event and never a duplicate;
FX_LIVE asserts the marker is left in place and never converted. The unborn FX_UNBORN case asserts the
both-absent form with empty parents and never carries a `stateBefore`, a `stateAfter`, or a `parents`
entry; the fallback FX_FALLBACK case asserts the operation token appended after the marker's diagnostics
and never a dropped or reordered diagnostics list.

Closing mandate on one-to-one case fidelity. Every case in the frontmatter test suite above, without
exception, is realized by exactly one dedicated test that builds that case's own store or hands the
mapping that case's own operation, and asserts that case's own pinned observable, neither narrower nor
recomputed. A test that inspects a different or narrower property than its case declares, that swaps in a
lighter or neighboring fixture, that weakens a pinned equality into an `is_ok` or inequality-only check,
or that reuses a sibling case's values, does not discharge the case and leaves it untested. Two cases
that share a fixture but assert different observables are two separate cases, each owed its own verbatim
test: the three FX_GEN cases never discharge one another, the two FX_DERIV cases never discharge one
another, the two FX_UNBORN cases never discharge one another, and the two FX_FALLBACK cases never
discharge one another. Supplemental tests beyond the suite are named for what they add and are never
counted as, nor substituted for, any suite case's dedicated test. The number of dedicated tests is
therefore at least the number of frontmatter cases, and each case above is discharged by its own verbatim
test.

Write no explanatory line or block comments in the generated code, and no doc comment on any private
item. The crate keeps its module-level `//!` summary. Every public function carries a `///` doc comment
restating its contract; the private helper functions and private constants of this module carry no doc
comment. Beyond the module summary and these public-item doc comments the code carries no commentary of
any kind. Use no em dashes anywhere in the generated code except the two U+2014 characters the pinned
stdout lines carry, which the Rust source expresses with the escape `\u{2014}` exactly where each is
described above.
