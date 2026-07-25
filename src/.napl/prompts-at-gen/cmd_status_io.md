# The `napl status` command

This module is the command shell for `napl status`: it classifies every prompt in
the project and exits non-zero when any prompt is in a drift or unattributed state.
Before classifying, it heals moved generated files (a side effect that can rewrite
the module map on disk), then discovers the prompt files, checks for duplicate
module declarations, and prints one status line per prompt. Every path reads or
writes the real filesystem, so this is an **I/O shell**, not a pure module: it
declares no given/expect corpus. Its behavior is pinned by the conformance suite (the
status scenarios) and must match the hand-written `cmd_status.rs` byte for byte: the
same heal-then-classify order, the same printed lines, and the same exit code.

The error-carrying operations return `Result<i32, String>` where the `String` is the
bare error message. The CLI shell that wraps this module maps that string into its
own error type unchanged, so it must be byte-identical to what the CLI already
surfaces: a map/journal read or write failure and a heal failure are the strings
those operations return; a directory-walk or file-read failure is the I/O error's
display (`to_string`); a duplicate-module or frontmatter failure is the exact message
text described below, with no prefix or wrapping.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned
by the toolchain. Leave it alone. Create this module as its own member crate in a
subdirectory named `cmd_status_io/`: `cmd_status_io/Cargo.toml` (package name
`cmd_status_io`) and `cmd_status_io/src/lib.rs`. Touch nothing outside
`cmd_status_io/`. Ensure `cargo test` passes from the workspace root before
finishing. Add no external dependencies.

## The clock seam

The heal step journals move entries stamped with a timestamp. The timestamp source
is not read here; it is injected as `now: &dyn Fn() -> String`, exactly the seam the
healing shell already expects. This module never reads the wall clock itself; it only
forwards `now` into the heal call.

## Builds on other modules of this workspace

Use each module's public API. Do not reimplement its types or logic, and do not
depend on any hand-written crate.

- **`paths_core`** (`../paths_core`): `resolve_paths(root: &Path) -> NaplPaths`
  resolves the project paths; `NaplPaths` has public fields `map_path: PathBuf`,
  `journal_path: PathBuf`, and `lock_path: PathBuf`. `rel_to(root: &Path, path:
  &Path) -> String` renders a path relative to `root` in posix form.
- **`state_io`** (`../state_io`): `read_map(map_path: &Path) -> Result<NaplMap,
  String>` reads the module map; `write_map(map_path: &Path, map: &NaplMap) ->
  Result<(), String>` writes it; `read_journal(journal_path: &Path) ->
  Result<(Vec<JournalEntry>, Vec<String>), String>` reads the journal (its second
  element is the skip-warnings, which this command discards); `load_prompt_aliases(
  lock_path: &Path) -> Vec<String>` resolves the prompt-file aliases, never failing.
- **`healing_io`** (`../healing_io`): `heal_moved_files(root: &Path, paths:
  &NaplPaths, map: &mut NaplMap, journal: &[JournalEntry], now: &dyn Fn() -> String)
  -> Result<Vec<HealedMove>, String>` heals moved files, mutating `map` in place and
  appending move journal entries. The returned vector is empty when nothing moved.
- **`paths_walk`** (`../paths_walk`): `find_prompt_files(root: &Path, aliases:
  &[String]) -> std::io::Result<Vec<PathBuf>>` discovers every prompt file under
  `root`, in sorted order.
- **`discovery_core`** (`../discovery_core`): `find_duplicate_module(files: &[(String,
  String)]) -> Option<String>` takes `(raw, rel)` pairs of prompt contents and their
  relative paths and returns the exact duplicate-module error message when two
  prompts declare the same module, otherwise `None`.
- **`statusclass_io`** (`../statusclass_io`): `classify(root: &Path, rel_path: &str,
  raw: &str, module: &str, targets: &[String], map: &NaplMap) -> Result<StatusEntry,
  String>` classifies one prompt into a status entry.
- **`statusclass_render`** (`../statusclass_render`): `StatusEntry` is the classified
  status; `line(&self) -> String` renders its one-line report and `is_error(&self) ->
  bool` reports whether it is a drift or unattributed state.
- **`schemas_frontmatter`** (`../schemas_frontmatter`): `parse_frontmatter(raw: &str)
  -> Result<ParsedPrompt, FrontmatterError>` parses a prompt's frontmatter.
  `ParsedPrompt` has a public field `frontmatter: Frontmatter`, and `Frontmatter` has
  public fields `module: String` and `targets: Vec<String>`. `FrontmatterError` is an
  enum whose variants are `MissingFrontmatter`, `InvalidYaml(serde_yaml::Error)`,
  `EmptyModule`, and `InvalidTestField { test_name: String, field: &'static str }`.
- **`schemas_map`** (`../schemas_map`): `NaplMap` is the module map type.
- **`schemas_journal`** (`../schemas_journal`): `JournalEntry` is one journal record.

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

## `run(root, now) -> Result<i32, String>`

`run(root: &std::path::Path, now: &dyn Fn() -> String) -> Result<i32, String>`. Run
status classification across all prompts. Proceed in exactly this order.

1. Resolve the paths with `resolve_paths(root)`.

2. Read the map with `read_map(map_path)`, returning its `Err` unchanged on failure.

3. Read the journal with `read_journal(journal_path)`, returning its `Err` unchanged
   on failure. Keep only the entries; discard the skip-warnings (this command does not
   print them).

4. Heal moved files: call `heal_moved_files(root, &paths, &mut map, &journal, now)`,
   returning its `Err` unchanged on failure. This may mutate the map in place. If the
   returned vector of heals is not empty, persist the mutated map with
   `write_map(map_path, &map)`, returning its `Err` unchanged on failure. If no heals
   were applied, do not write the map.

5. Resolve the prompt aliases with `load_prompt_aliases(lock_path)`.

6. Discover the prompt files with `find_prompt_files(root, &aliases)`, returning the
   I/O error's display string on failure.

7. Check for duplicate module declarations. Build a list of `(raw, rel)` pairs by
   reading each discovered prompt file: attempt to read its contents, and when the
   read fails, skip that file (do not error); otherwise pair its contents with its
   path rendered relative to `root` by `rel_to`. Pass the collected pairs to
   `find_duplicate_module`; when it returns `Some(message)`, return `Err(message)` at
   once.

8. Classify each prompt. Track whether any prompt is in an error state, starting
   false. For each discovered prompt file, in order: render its path relative to
   `root` with `rel_to`; read its contents, returning the I/O error's display string
   on a read failure; parse its frontmatter with `parse_frontmatter`, converting a
   failure into the frontmatter-error message above and returning it as `Err`;
   classify it with `classify(root, &rel, &raw, &frontmatter.module,
   &frontmatter.targets, &map)`, returning its `Err` unchanged on failure. If the
   resulting entry `is_error`, set the error flag true. Print the entry's `line` on
   its own line.

9. Return `Ok(0)` when no prompt was in an error state, or `Ok(1)` when at least one
   was (the exit code is the error flag as an `i32`, false being 0 and true being 1).
