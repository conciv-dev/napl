# The `napl gen <target>` command

This module is the I/O skeleton of the generator: it runs the coding agent that writes
target code from prompts, gates each module on its test command, locks the accepted
files, and derives the IR, the span attribution, and the machine layer. It is the
orchestration counterpart of the toolchain's `gen` flow, and it is the last and largest
command shell to be generated. Every path reads or writes the real filesystem, spawns a
subprocess, or drives the coding agent, so this is an **I/O shell**, not a pure module:
it declares no given/expect corpus. Its behavior is pinned by the conformance suite (the
gen scenarios and the undeclared-dependency scenario) and must match the hand-written
`cmd_gen.rs` byte for byte: the same order of operations, the same printed lines in the
same order, the same journal, map, attribution, IR, and machine-layer writes, the same
file locking, and the same exit code.

The error-carrying operations return `Result<i32, String>` where the `String` is the
bare error message. The CLI shell that wraps this module maps that string into its own
error type unchanged, so every message must be byte-identical to what the CLI already
surfaces: a map, journal, or lock read or write failure is the string that operation
returns; a directory-walk, file-read, file-write, or mode-change I/O failure is the I/O
error's display (`to_string`); a duplicate-module failure is the exact duplicate-module
message; a frontmatter failure is the exact message text described below; and the
generator's own failures (drift blocked, code generation failed, attribution failed,
no-op check failed, undeclared dependency) are the exact strings pinned below, with no
prefix or wrapping.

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
how or why the code works is omitted rather than written as a comment.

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
- The clock is injected as `now: &dyn Fn() -> String`. Every journal entry is stamped
  with `now()`. This module never reads the wall clock itself.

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

## Builds on other modules of this workspace

Use each module's public API. Do not reimplement its types or logic, and do not depend on
any hand-written crate. Each declared dependency is a sibling crate; read its real public
API from its own source rather than assuming a signature here.

The changed-set is derived by comparing the two hash snapshots directly, never through a
separate snapshot-diff dependency: the absolute paths whose hash in the after snapshot
differs from the before snapshot (present-and-changed or newly-present), sorted.

A schema validation error becomes a `String` through its `to_string()` wherever a
validation error must become a `String`.

## `run(root, target, force, full, module, run_agent, complete, now) -> Result<i32, String>`

Resolve the paths with `resolve_paths(root)`. Acquire the gen lock with
`acquire_gen_lock(gen_lock_path)`, returning its `Err` unchanged. Run the locked body
(below), capturing its result without returning early. Release the lock with `release()`.
Only after releasing, if the locked body failed, return its `Err`. Otherwise print exactly
one line to standard output, where `{generated}` and `{skipped}` are the counts of the two
lists the body returns:

        generated {generated}, skipped {skipped}

and return `Ok(0)`.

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

5. Read the map with `read_map(map_path)` into a mutable local, returning its `Err`
   unchanged.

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

10. Read the journal with `read_journal(journal_path)` into a mutable local, returning its
    `Err` unchanged. Print each skip-warning on its own line to standard output, in order,
    then keep only the entries.

11. Heal moved files with `heal_moved_files(root, &paths, &mut map, &journal, now)`,
    returning its `Err` unchanged. If any heals were applied, persist the map with
    `write_map(map_path, &map)` (returning its `Err` unchanged) and re-read the journal with
    `read_journal(journal_path)`, keeping only its entries.

12. Seed a next-gen counter with `next_gen_number(&journal)`. Build a set of already-journaled
    file paths: every `path` of every `file` of every journal entry.

13. When `force` is false, detect drift: build the module-to-prompt-path map by passing the
    `(raw, rel)` pairs to `module_paths_from`, then call `detect_gen_drift(root, target,
    &map, &journal, module, &prompt_paths)`, returning its `Err` unchanged. When the drift
    list is non-empty, print `format_gen_drift_report(&drifts, target)` on its own line, then
    return an `Err` with exactly this message, where `{count}` is the sum over the drifts of
    each drift's file count and `{modules}` is the number of drifts:

        gen blocked: {count} generated file(s) across {modules} module(s) have drifted from their prompts for target '{target}'. Resolve the drift shown above, or pass --force to discard the edits and regenerate.

14. Start two empty lists, the generated module names and the skipped module names, then run
    the per-prompt loop below.

15. After the loop, persist the map with `write_map(map_path, &map)`, returning its `Err`
    unchanged, and return the two lists.

## The per-prompt loop

For each discovered prompt file, in order:

1. Read the file, returning the I/O error's display on failure. Render its path relative to
   `root` by `rel_to` (call it the prompt rel). Parse its frontmatter, converting a failure
   into the frontmatter-error message and returning it as `Err`. Keep the frontmatter and the
   body. If the frontmatter's `targets` does not contain `target`, skip to the next file. Let
   `module` be the frontmatter's module. When `module` is scoped (the injected `module`
   argument is `Some(scope)`) and `module` is not that scope, skip to the next file.

2. Compute the machine extension with `machine_extension_for_prompt` over the file path.
   Compute the prompt hash with `content_hash` over the full raw file. If
   `is_prompt_gen_stale(map.prompts.get(module), target, &prompt_hash, force)` is false, push
   `module` onto the skipped list, print the following line, and skip to the next file:

        skip    {module} ({target}) up to date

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
   yields the journal mode, the task plan, and the unlock list, and unlocks the files: for
   each file in the builder's unlock list, when `root` joined with it exists, set its mode to
   `WRITABLE_MODE` (ignore any failure).

8. Compute the prior prompt-hash-at-gen: the `prompt_hash_at_gen` of this module's target
   record in the map, if any. The prompt changed when that prior hash is present and differs
   from the current prompt hash.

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
    When the recomputed changed set is non-empty but the retry's
    tests did not pass, return an `Err` with exactly this message:

        code generation failed for module '{module}' ({target}): the change-required retry produced edits but its tests did not pass.

    Replace the agent output with the retry's output.

14. The no-op case holds when the prompt changed and the changed set is (still) empty.

15. Build the journal files (described under "The journal files") from the changed set, the
    before and after snapshots, the prior contents, and the already-journaled set. Compute the
    prompt diff with `compute_prompt_diff(prior_body, body)` where `prior_body` is the prior
    prompt body loaded from disk (below), passed as an optional string slice.

16. Assemble the attributed set. Start with the changed set's paths, each rendered relative to
    `root` by `rel_to`. Then, for this module's target record in the map, if present, add each
    of its recorded files that still exists on disk (join with `root`) and is not already
    present. Sort and dedup the list. From it, build two parallel collections, keeping only
    entries whose absolute path (join with `root`) exists: an attributed record carrying the
    absolute path as a string and the target-relative posix path (rendered by `rel_to` from the
    target directory, with platform separators replaced by forward slashes); and a file input
    carrying the root-relative path and the hash (the after snapshot's hash for that absolute
    path when present, else `content_hash` of the file's content read from disk, defaulting to
    empty on read failure).

17. Build the numbered files (described under "The numbered files") from the attributed records.
    Build the numbered body as `number_lines(&prompt_body_lines(raw).lines)`. Derive the IR
    (below).

18. Compute the change summary: the string `NO CHANGES` when the changed set is empty or the
    numbered-files text is blank after trimming, otherwise a clone of the numbered-files text.

19. When the numbered-files text is blank after trimming (the no-source-files branch):

    a. Derive the machine layer (below), capturing the entries and an optional error.

    b. When the no-op case holds, enforce the no-op (below); a returned `Err` propagates.

    c. Lock the attributed files: for each attributed record, set its absolute path's mode to
       `READONLY_MODE`, returning the I/O error's display on failure.

    d. Record the attribution with `record_attribution` using an `AttributionInput` whose `rel`
       and `module` are the module, whose `prompt_hash` is the prompt hash, whose `target` is
       the target, whose `declared_targets` is the frontmatter's `targets`, and whose `files`
       are the file inputs. Write the prior body (below). Write the machine layer (below).
       Print, in this order:

            attributed {count} file(s) to {module}
            attribution: no source files to map; span attribution skipped
            machine layer: {count} entr(ies) -> {path}

       each indented by two leading spaces, where the first `{count}` is the number of file
       inputs, the second `{count}` is the number of machine-layer entries, and `{path}` is
       `rel_to(root, ml_dir.join("{module}{machine_ext}"))`.

    e. Record the journal (below). Push `module` onto the generated list and continue to the
       next prompt.

20. Otherwise (the numbered-files text is non-blank), derive the attribution (below). On
    success keep it; on failure: record the module as unattributed with `record_unattributed`
    using an `UnattributedInput` with the same fields as above except `files` is the file
    inputs' root-relative paths; persist the map with `write_map(map_path, &map)` (returning
    its `Err` unchanged); print this line, then return an `Err`:

            FAILED attribution for '{module}' ({target}); files left unlocked, target marked unattributed

    indented by two leading spaces, and the `Err` is exactly, where `{cause}` is the attribution
    derivation's error string:

        gen failed for module '{module}' ({target}): required prompt attribution could not be derived after {MAX_ATTEMPTS} attempts. The generated files were left unlocked and the target is marked unattributed; re-run 'napl gen {target} --force' after resolving the issue. {cause}

21. Derive the machine layer (below), capturing the entries and an optional error. When the
    no-op case holds, enforce the no-op (below); a returned `Err` propagates.

22. Lock the attributed files as in step 19c. Record the attribution as in step 19d. Write the
    prior body. Write the attribution YAML: create the attribution directory, then write
    `attribution_to_yaml(&attribution)` to it joined with `{module}.yaml`. Write the machine
    layer. Print, in this order:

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

23. Record the journal (below). Push `module` onto the generated list and continue.

## Loading and writing prior state

- The prior prompt body is `std::fs::read_to_string(prompts_at_gen_dir.join("{module}.md"))`,
  as an `Option` (absent on any failure).
- Write the prior body: `write(prompts_at_gen_dir.join("{module}.md"), body)`, returning the
  I/O error's display on failure.
- The prior attribution loads `std::fs::read_to_string(attribution_dir.join("{module}.yaml"))`,
  parses it as YAML into a `serde_yaml::Value`, converts to a `serde_json::Value`, and validates
  with `validate_attribution`; it is the resulting `Attribution` only when its `target` equals
  the current target, otherwise absent. Any failure yields absent.

## Mode selection

Look up this module's target record in the map (`map.prompts.get(module)` then its `targets.get(
target)`). Its owned files are that record's `files` (empty when absent). Decide whether an
incremental gen is possible with `can_incremental(full, the record is present, the record's
`unattributed` equals `Some(true)`, the record's `prompt_hash_at_gen` is present)`.

When incremental is possible, load the prior body and the prior attribution (above). When both
are present:

- Diff the prior body against the current body with `diff_body_lines`. Select the intersecting
  entries with `select_intersecting_entries(&prior_attribution.entries, &diff.changed_old_lines)`.
- Compute the target-relative-to-root string as `rel_to(root, src_dir.join(target))`. Build the
  unlock list with `incremental_unlock_list(&owned_files, &intersecting, &target_rel_to_root)`.
- Print `incremental_mode_message(diff.changed_old_lines.len() + diff.changed_new_lines.len(),
  intersecting.len())` on its own line.
- Build the owned-relative list: each owned file, joined with `root`, rendered relative to the
  target directory by `rel_to`, with platform separators replaced by forward slashes.
- Yield the journal mode `Incremental`, an incremental task plan carrying an `IncrementalTaskInput`
  whose `module` is the module, whose `diff` is the diff's `unified`, whose `intersecting_entries`
  are the selected entries, and whose `owned_files` are the owned-relative list, and the unlock
  list just built.

When incremental is possible but the prior body or attribution is missing, print
`full_mode_message(FullModeReason::NoPriorOnDisk)`. Otherwise, when `full` is set, print
`full_mode_message(FullModeReason::ForcedFull)`; else print
`full_mode_message(FullModeReason::NoPriorGen)`. In every full case, yield the journal mode `Full`,
a full task plan carrying the dependency list, and the owned files as the unlock list.

## Building the task

The task text for a plan and an optional failure is `build_agent_task(adapter, frontmatter, body,
&deps, failure)` for a full plan (using the plan's dependency list), or `build_incremental_task(
adapter, frontmatter, body, &input, failure)` for an incremental plan (using the plan's input).

## The attempt loop

Track an optional failure string (initially none), the last agent output (initially empty), and an
optional gate error (initially none). For each attempt from one through `MAX_ATTEMPTS`:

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

4. When its code is non-zero: clear the gate error, set the failure to the command's output, print
   the following line, and continue:

        attempt {attempt}/{MAX_ATTEMPTS}: tests failed

   indented by two leading spaces.

After the loop without success, report failure carrying the last output and the last gate error.

### The deps gate error

Read the gate's Cargo.toml path with `std::fs::read_to_string`, defaulting to empty on failure.
Extract its path-dependency crate names: scan the lines, tracking whether the current section is a
dependency table (a line that trims to something starting with `[` sets the section; it counts as a
dependency table only when it trims exactly to `[dependencies]`, so the gate polices the runtime
dependency table alone and a sibling path dependency declared under `[dev-dependencies]` or any other
table is not policed); within such a section, for each non-empty line that does not start with `#`,
split on the first `=`; when the value (left-trimmed) starts with `{` and contains `path`, take the
trimmed name. Sort and dedup the names. Then, for each such crate name not present in the gate's
declared set, the gate error is exactly this (report the first):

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

Otherwise: when the entries are non-empty, write the machine layer (above). Persist the map with
`write_map(map_path, &map)`, returning its `Err` unchanged. The failure reason is `the machine-layer
derivation failed ({error})` when there was a derivation error, otherwise exactly:

        the machine layer produced no "no-op" entry explaining why nothing changed

Print the following line, indented by two leading spaces, then fail:

        FAILED no-op check for '{module}' ({target}); module left stale, promptHashAtGen not updated

and the failure is exactly this message, where `{reason}` is the reason just built:

        gen failed for module '{module}' ({target}): the prompt changed but the coding agent made no source edits, and {reason}. The requested change was NOT applied and the module is left stale; refine the prompt and re-run 'napl gen {target} --module {module} --force'.

## The journal files

For each absolute path in the changed set, in order: read its content, skipping on a read failure.
Render its path relative to `root` by `rel_to`, with platform separators replaced by forward slashes
(the rel path). The prior content for the patch is the prior-contents snapshot's entry for the
absolute path when the already-journaled set contains the rel path, otherwise absent. Build a
`JournalFile` whose `path` is the rel path, whose `patch` is `file_patch(prior, &content)`, whose
`hash_before` is the before snapshot's entry for the absolute path (cloned), and whose `hash_after`
is the after snapshot's entry (cloned) or `content_hash` of the content when absent.

## Recording the journal

Build a `JournalEntry` whose `gen` is the next-gen counter, whose `timestamp` is `now()`, whose
`module` is the module, whose `target` is the target, whose `prompt_hash` is the prompt hash, whose
`prompt_diff` is the prompt diff, whose `mode` is the builder's journal mode, and whose `files` are
the journal files. Append it with `append_journal_entry(journal_path, &entry)`, returning its `Err`
unchanged. Insert each journal file's path into the already-journaled set. Print the following line,
indented by two leading spaces, where `{gen}` is the counter, `{count}` is the number of journal
files, and `{path}` is `rel_to(root, journal_path)`:

        journal: gen #{gen} recorded ({count} file patch(es)) -> {path}

Then increment the next-gen counter.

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

## Deps gate test to include

Alongside the crate's other tests, include a `#[cfg(test)]` test that pins the deferral of
dev-dependency policing. Build a member `Cargo.toml` whose `[dev-dependencies]` table declares a
sibling path dependency `hash = { path = "../hash" }` and whose runtime `[dependencies]` table
declares nothing undeclared, gate it for module `m` and target `rust` with an empty declared set, and
assert the gate reports no error. Dev-dependencies are exempt from the gate by design until the
devDeps frontmatter convention lands, so a sibling path dependency present only under
`[dev-dependencies]` must pass the gate even when it is absent from the declared set. The test must
fail if the gate ever scanned `[dev-dependencies]` and rejected the exempt sibling.

## Declared-crate lock test to include

Alongside the crate's other tests, include a `#[cfg(test)]` test that refreshes a declared member crate
and then asserts both toolchain-owned files are locked read-only: after refreshing the crate for a first
grouped module, its `src/lib.rs` and its `Cargo.toml` each have mode `READONLY_MODE`. Refresh the same
crate a second time for another grouped module and assert the rewrite succeeds and both files are
`READONLY_MODE` again, proving the re-run unlocks the previously locked files, rewrites them, and
re-locks them rather than failing on the read-only file or leaving either at `WRITABLE_MODE`.
