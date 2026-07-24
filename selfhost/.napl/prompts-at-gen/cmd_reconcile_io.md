# The `napl reconcile <target>` command

This module is the command shell for `napl reconcile`: it folds drifted hand edits
back into the prompt, the durable source of truth. For each drifted module it runs
the configured coding agent with a reconcile task that amends the prompt so a future
regeneration reproduces the edited behavior, then accepts the edited source as the
new baseline, journals a reconcile entry, and leaves the module stale for the next
gen. Every path reads or writes the real filesystem or spawns the agent, so this is
an **I/O shell**, not a pure module: it declares no given/expect corpus. Its behavior
is pinned by the conformance suite (the reconcile scenarios) and must match the
hand-written `cmd_reconcile.rs` byte for byte: the same detect-then-amend-then-accept
order, the same printed lines in the same order, the same journal and map writes, and
the same exit code.

The error-carrying operations return `Result<i32, String>` where the `String` is the
bare error message. The CLI shell that wraps this module maps that string into its own
error type unchanged, so it must be byte-identical to what the CLI already surfaces: a
map, journal, or lock read or write failure and a drift-detection failure are the
strings those operations return; a directory-walk failure is the I/O error's display
(`to_string`); a file-read, file-write, or mode-change I/O failure is the I/O error's
display (`to_string`); a duplicate-module failure is the exact duplicate-module
message; and a frontmatter failure is the exact message text described below, with no
prefix or wrapping.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned by
the toolchain. Leave it alone. Create this module as its own member crate in a
subdirectory named `cmd_reconcile_io/`: `cmd_reconcile_io/Cargo.toml` (package name
`cmd_reconcile_io`) and `cmd_reconcile_io/src/lib.rs`. Touch nothing outside
`cmd_reconcile_io/`. Ensure `cargo test` passes from the workspace root before
finishing. Add no external dependencies.

## The two injected seams

Two behaviors this command needs cannot be reached from this crate, so they are passed
in as function references, exactly the seam the process and healing shells already use.

- The coding-agent run is injected as `run_agent: &dyn Fn(&str) -> Result<(), String>`.
  It receives the reconcile task text, drives the configured engine to amend the prompt
  file in place, and returns `Ok(())` on success or `Err(message)` carrying the bare
  error string on failure. This module never resolves the engine, the model, the agent
  tools, or the backend itself: all of that engine dispatch stays in the wrapping CLI
  shell, which builds this closure. When the closure returns `Err`, return that string
  unchanged.
- The clock is injected as `now: &dyn Fn() -> String`. Each reconcile journal entry is
  stamped with `now()`. This module never reads the wall clock itself.

## The frontmatter error contract

`parse_frontmatter`'s own error `Display` rewords the messages the CLI's contract
depends on, so this module does not print that `Display`. Instead, when
`parse_frontmatter` fails, convert the `FrontmatterError` into exactly these message
strings (this is the pinned observable contract) and return it as the `Err`:

- `MissingFrontmatter` becomes:

        missing YAML frontmatter: a prompt file must start with a --- delimited block

- `InvalidYaml(inner)` becomes `invalid YAML frontmatter: {inner}` where `{inner}` is
  the inner `serde_yaml` error's `Display`.
- `EmptyModule` becomes:

        module must not be empty

- `InvalidTestField { field, .. }` becomes `{field} must be a mapping` where `{field}`
  is the variant's `field`.

## Builds on other modules of this workspace

Use each module's public API. Do not reimplement its types or logic, and do not depend
on any hand-written crate.

- **`paths_core`** (`../paths_core`): `resolve_paths(root: &Path) -> NaplPaths` resolves
  the project paths; `NaplPaths` has public fields `map_path: PathBuf`, `journal_path:
  PathBuf`, `lock_path: PathBuf`, and `gen_lock_path: PathBuf`. `rel_to(root: &Path,
  path: &Path) -> String` renders a path relative to `root` in posix form.
- **`paths_walk`** (`../paths_walk`): `find_prompt_files(root: &Path, aliases: &[String])
  -> std::io::Result<Vec<PathBuf>>` discovers every prompt file under `root`, in sorted
  order.
- **`state_io`** (`../state_io`): `read_map(map_path: &Path) -> Result<NaplMap, String>`
  reads the module map; `write_map(map_path: &Path, map: &NaplMap) -> Result<(), String>`
  writes it; `read_journal(journal_path: &Path) -> Result<(Vec<JournalEntry>,
  Vec<String>), String>` reads the journal (its second element is the skip-warnings);
  `append_journal_entry(journal_path: &Path, entry: &JournalEntry) -> Result<(), String>`
  appends one entry; `load_prompt_aliases(lock_path: &Path) -> Vec<String>` resolves the
  prompt-file aliases, never failing.
- **`discovery_core`** (`../discovery_core`): `find_duplicate_module(files: &[(String,
  String)]) -> Option<String>` takes `(raw, rel)` pairs of prompt contents and their
  relative paths and returns the exact duplicate-module error message when two prompts
  declare the same module, otherwise `None`. `module_paths_from(files: &[(String,
  String)]) -> BTreeMap<String, String>` maps each declared module name to its prompt
  file's relative path from the same `(raw, rel)` pairs.
- **`driftdetect_io`** (`../driftdetect_io`): `detect_gen_drift(root: &Path, target: &str,
  map: &NaplMap, journal: &[JournalEntry], module_scope: Option<&str>, prompt_paths:
  &BTreeMap<String, String>) -> Result<Vec<ModuleDrift>, String>` detects the drifted,
  attributed files of `target` across every module in `map`, narrowed to `module_scope`
  when set.
- **`reconcile_derive`** (`../reconcile_derive`): `editable_drifted(files: &[DriftedFile])
  -> Vec<&DriftedFile>` returns the drifted files that can be folded back (edited files
  whose current content is available), in their original order. `build_reconcile_files(
  files: &[DriftedFile]) -> Vec<ReconcileFile>` builds the per-file reconcile inputs from
  the same slice.
- **`drift`** (`../drift`): `ModuleDrift` has public fields `module: String`,
  `prompt_file: String`, and `files: Vec<DriftedFile>`. `DriftedFile` has public fields
  `file: String`, `expected_hash: Option<String>`, and `baseline: Option<String>`.
- **`prompts`** (`../prompts`): `build_reconcile_task(module: &str, prompt_file: &str,
  body: &str, files: &[ReconcileFile]) -> String` builds the coding-agent task text.
  `ReconcileFile` is the per-file reconcile input.
- **`incremental`** (`../incremental`): `diff_body_lines(old_body: &str, new_body: &str)
  -> BodyLineDiff` diffs two prompt bodies; `BodyLineDiff` has a public field `unified:
  String`.
- **`text_diff`** (`../text_diff`): `unified_diff(before: &str, after: &str) -> String`
  renders a unified diff.
- **`hash`** (`../hash`): `content_hash(content: &str) -> String` hashes file content.
- **`process_run`** (`../process_run`): `acquire_gen_lock(lock_path: &Path) ->
  Result<GenLock, String>` acquires the gen lock with the real process id; `GenLock` has
  a method `release(&self)` that removes the lock file.
- **`fsutil_io`** (`../fsutil_io`): `set_mode(path: &Path, mode: u32) -> std::io::Result<()>`
  sets a file's permission bits; `READONLY_MODE: u32` is the read-only mode (`0o444`).
- **`schemas_frontmatter`** (`../schemas_frontmatter`): `parse_frontmatter(raw: &str) ->
  Result<ParsedPrompt, FrontmatterError>` parses a prompt. `ParsedPrompt` has a public
  field `body: String`. `FrontmatterError` is an enum whose variants are
  `MissingFrontmatter`, `InvalidYaml(serde_yaml::Error)`, `EmptyModule`, and
  `InvalidTestField { test_name: String, field: &'static str }`.
- **`schemas_journal`** (`../schemas_journal`): `JournalEntry` is one journal record with
  public fields `gen: i64`, `timestamp: String`, `module: String`, `target: String`,
  `prompt_hash: String`, `prompt_diff: String`, `mode: JournalMode`, and `files:
  Vec<JournalFile>`. `JournalFile` has public fields `path: String`, `patch: String`,
  `hash_before: Option<String>`, and `hash_after: String`. `JournalMode::Reconcile` is
  the reconcile mode. `next_gen_number(entries: &[JournalEntry]) -> i64` returns the next
  gen number.
- **`schemas_map`** (`../schemas_map`): `NaplMap` is the module map; its `files` field is
  an ordered map keyed by file path whose records (`FileRecord`) have a public field
  `hash: String`.

## `run(root, target, module, run_agent, now) -> Result<i32, String>`

`run(root: &std::path::Path, target: &str, module: Option<&str>, run_agent: &dyn Fn(&str)
-> Result<(), String>, now: &dyn Fn() -> String) -> Result<i32, String>`. Reconcile the
drifted files of `target`, optionally scoped to a single `module`. Proceed in exactly
this order.

1. Resolve the paths with `resolve_paths(root)`.

2. Read the map with `read_map(map_path)`, returning its `Err` unchanged on failure. Keep
   it in a mutable local, since reconciling updates it.

3. Read the journal with `read_journal(journal_path)`, returning its `Err` unchanged on
   failure. Print each skip-warning on its own line to standard output, in order, then
   keep only the entries.

4. Resolve the prompt aliases with `load_prompt_aliases(lock_path)`.

5. Discover the prompt files with `find_prompt_files(root, &aliases)`, returning the I/O
   error's display string on failure.

6. Build a list of `(raw, rel)` pairs from the discovered prompt files: for each file,
   attempt to read its contents, and when the read fails, skip that file (do not error);
   otherwise pair its contents with its path rendered relative to `root` by `rel_to`.

7. Check for duplicate module declarations by passing the collected pairs to
   `find_duplicate_module`; when it returns `Some(message)`, return `Err(message)` at
   once.

8. Build the module-to-prompt-path map by passing the same pairs to `module_paths_from`.

9. Detect drift with `detect_gen_drift(root, target, &map, &journal, module,
   &prompt_paths)`, returning its `Err` unchanged on failure.

10. If there are no drifts, print exactly one line, `nothing to reconcile — no drifted
    files for target '{target}'.`, and return `Ok(0)`.

11. Acquire the gen lock with `acquire_gen_lock(gen_lock_path)`, returning its `Err`
    unchanged on failure.

12. Run the reconcile loop (below), capturing its result without returning early. Then
    release the lock with `release()`. Only after releasing, if the loop failed, return
    its `Err`; otherwise print exactly one line, `reconciled {modules} module(s), {files}
    file(s)`, where `{modules}` and `{files}` are the totals the loop returns, and return
    `Ok(0)`.

## The reconcile loop

Seed a next-gen counter with `next_gen_number(&journal)`. Track a reconciled-modules
total and a reconciled-files total, both starting at zero. For each `ModuleDrift` in the
detected drifts, in order:

1. Compute the editable files with `editable_drifted(&drift.files)`. Let `missing` be the
   count of `drift.files` minus the count of editable files. When `missing` is greater
   than zero, print exactly this line:

        note: {missing} file(s) in module {module} were deleted, not edited — skipping them (run 'napl gen {target} --module {module} --force' to restore).

   indented by two leading spaces, where `{module}` is `drift.module` (both occurrences)
   and `{target}` is the target. When the editable list is empty, skip to the next drift
   without printing anything else for this one.

2. Print exactly this line (no leading indent), where `{count}` is the editable count:

        reconcile {module} ({target}) — {count} drifted file(s) from {prompt_file}

   using `drift.module`, the target, and `drift.prompt_file`.

3. Read the prompt file at `root` joined with `drift.prompt_file`; on an I/O read failure
   return the I/O error's display string. Parse its frontmatter with `parse_frontmatter`,
   converting a failure into the frontmatter-error message above and returning it as
   `Err`; keep its `body` as the before-body.

4. Build the reconcile inputs with `build_reconcile_files(&drift.files)` and the task text
   with `build_reconcile_task(&drift.module, &drift.prompt_file, &before_body, &files)`.

5. Print exactly this line, indented by two leading spaces:

        amending prompt {prompt_file} via the coding agent

   using `drift.prompt_file`. Then run the agent with `run_agent(&task)`, returning its
   `Err` string unchanged on failure.

6. Read the prompt file again; on an I/O read failure return the I/O error's display
   string. Parse its frontmatter (same conversion as before) and keep its `body` as the
   after-body. Compute the prompt hash with `content_hash` over the full re-read prompt
   text. The prompt diff is the empty string when the before-body and after-body are
   equal, otherwise the `unified` field of `diff_body_lines(&before_body, &after_body)`.

7. Collect the journal files. Start an empty list. For each editable drifted file, in
   order:

   a. Read the source file at `root` joined with the file's path; on an I/O read failure
      return the I/O error's display string. Compute its current hash with `content_hash`.

   b. Build the patch with `unified_diff(baseline, current)`, where `baseline` is the
      file's `baseline` field as a string slice defaulting to the empty string when
      absent, and `current` is the just-read content.

   c. If the map's `files` has a record for this file's path, clone it, set its `hash` to
      the current hash, and reinsert it under the same path. If there is no such record,
      change nothing.

   d. Re-lock the file at its path to read-only with `set_mode(path, READONLY_MODE)`; on
      an I/O failure return the I/O error's display string. Then print exactly this line,
      indented by two leading spaces:

            accepted {file} as the new baseline (re-locked 0444)

      using the file's path.

   e. Append a `JournalFile` to the list whose `path` is the file's path with every
      platform path separator replaced by a forward slash, whose `patch` is the patch,
      whose `hash_before` is a clone of the drifted file's `expected_hash`, and whose
      `hash_after` is the current hash. Increment the reconciled-files total.

8. Append one journal entry with `append_journal_entry(journal_path, &entry)`, returning
   its `Err` unchanged on failure, where the entry has `gen` set to the current next-gen
   counter, `timestamp` set to `now()`, `module` set to `drift.module`, `target` set to
   the target, `prompt_hash` set to the prompt hash, `prompt_diff` set to the prompt
   diff, `mode` set to `JournalMode::Reconcile`, and `files` set to the collected journal
   files. Then print exactly this line, indented by two leading spaces, where `{count}`
   is the number of journal files and `{journal}` is `rel_to(root, journal_path)`:

        journal: reconcile #{gen} recorded ({count} file patch(es)) -> {journal}

   using the current next-gen counter for `{gen}`. Then print exactly this line, indented
   by two leading spaces:

        module {module} left stale — run 'napl gen {target}' to regenerate from the amended prompt

   using `drift.module` and the target. Increment the next-gen counter and the
   reconciled-modules total.

After the loop, persist the map with `write_map(map_path, &map)`, returning its `Err`
unchanged on failure. The loop's result is the reconciled-modules total and the
reconciled-files total.
