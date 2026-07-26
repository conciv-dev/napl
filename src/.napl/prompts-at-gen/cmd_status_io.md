# The `napl status` command over the content-addressed store

This module is the store-backed command shell for `napl status`: it classifies every
prompt in the project and exits non-zero when any prompt is in a drift or unattributed
state. It replaces the journal-and-map shell: where the old command read `map.json` and
`journal.jsonl`, healed moved files by rewriting the map and appending journal move
entries, and then classified off the map, this variant opens the content-addressed store,
runs the startup recovery pass every store command runs, heals moved files by recording
`move` events (never a map rewrite), discovers the prompt files, checks for duplicate
module declarations, and prints one status line per prompt classified through the store's
derived-view reducer. Every path reads or writes the real filesystem or the store, so this
is an **I/O shell**, not a pure module: it declares no given/expect corpus. Its behavior is
pinned by the conformance suite (the status scenarios) and its printed lines and exit code
must remain byte-compatible with what the pre-store command produced: the same
heal-then-classify order, the same printed lines, and the same exit code.

The error-carrying operations return `Result<i32, String>` where the `String` is the bare
error message. The CLI shell that wraps this module maps that string into its own error
type unchanged, so it must be byte-identical to what the CLI already surfaces: a store or
recovery or heal failure is the string that operation returns; a directory-walk or
file-read failure is the I/O error's display (`to_string`); a duplicate-module or
frontmatter failure is the exact message text described below, with no prefix or wrapping.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned by the
toolchain. Leave it alone. Create this module as its own member crate in a subdirectory
named `cmd_status_io/`: `cmd_status_io/Cargo.toml` (package name `cmd_status_io`) and
`cmd_status_io/src/lib.rs`. Touch nothing outside `cmd_status_io/`. Ensure `cargo test`
passes from the workspace root before finishing. Add no external dependencies.

## The injected store seams

Three capabilities this command needs cannot be reached purely from a read handle, so they
are passed in as function references, exactly the seam pattern the healing and process
shells already use. Every one carries its own errors out as a bare `String` this module
returns unchanged.

- **Startup recovery** is injected as `recover: &dyn Fn() -> Result<(), String>`. It runs
  the store's recovery pass (marker classification, monotonic install to HEAD, litter
  handling), the pass every store command runs at startup. The wrapping CLI shell builds
  this over `store_io::recover` with the process host and liveness probe; this module never
  reads a clock or probes a process itself.
- **Move healing** is injected as `heal: &dyn Fn() -> Result<u64, String>`. It heals moved
  generated files by recording a store `move` event (zero blobs) for each relocation and
  returns the count of modules healed; it never rewrites a `map.json`. The heal is the
  store-backed replacement for the old map-rewriting heal, and its ambiguity refusals and
  stamping are the healing shell's own concern behind this closure.
- **The working-tree observer** is injected as `observe: &dyn Fn(&str, &str) ->
  Result<Option<String>, String>`, mapping a module name and a target name to the store
  tree name of that target's current on-disk generated tree (`Ok(None)` when absent). This
  module forwards it to `statusclass_io::classify_at_head` per module; the wrapping CLI shell
  builds it over the `snapshot_io` store-variant working-tree walk.

## The store handle

Resolve the store root from `paths_core` and open a read provider over it with
`store_io::DiskProvider::open(store_root)`, which performs no I/O at construction and
implements `store_reduce::ObjectProvider`. Pass the opened provider by reference to
`statusclass_io::classify_at_head` for every prompt. This module never reads `map.json` or
`journal.jsonl`, and never constructs a `NaplMap`.

## Builds on other modules of this workspace

Use each module's public API. Do not reimplement its types or logic, and do not depend on
any hand-written crate.

- **`paths_core`** (`../paths_core`): `resolve_paths(root: &Path) -> NaplPaths` resolves the
  project paths; the store variant of `NaplPaths` exposes the store root and the
  `lock_path`. `rel_to(root: &Path, path: &Path) -> String` renders a path relative to
  `root` in posix form. The exact accessor names for the store root and the live-tree root
  are verified at gen time against the authored `paths_core` store variant (PIN-AT-GEN).
- **`store_io`** (`../store_io`): `store_io::DiskProvider::open(root: &Path) -> DiskProvider`
  opens the on-disk read provider that implements `store_reduce::ObjectProvider`.
- **`store_reduce`** (`../store_reduce`): the `ObjectProvider` trait the provider satisfies;
  no query is called directly here, all classification runs through `statusclass_io`.
- **`paths_walk`** (`../paths_walk`): `find_prompt_files(root: &Path, aliases: &[String]) ->
  std::io::Result<Vec<PathBuf>>` discovers every prompt file under `root`, in sorted order.
- **`discovery_core`** (`../discovery_core`): `find_duplicate_module(files: &[(String,
  String)]) -> Option<String>` takes `(raw, rel)` pairs and returns the exact
  duplicate-module error message when two prompts declare the same module, otherwise `None`.
- **`statusclass_io`** (`../statusclass_io`): `classify_at_head<P: store_reduce::ObjectProvider>(
  provider: &P, root: &Path, rel_path: &str, module: &str, targets: &[String], observe:
  &dyn Fn(&str) -> Result<Option<String>, String>) -> Result<StatusEntry, String>`
  classifies one prompt through the store into a status entry. `classify_at_head` is the
  store-era classifier's transitional name during the dual window (HALT-A1b); this shell calls
  it, not the journal-era `classify`, and the retirement slice later switches this call site
  back to the canonical `classify`.
- **`statusclass_render`** (`../statusclass_render`): `StatusEntry` is the classified status;
  `line(&self) -> String` renders its one-line report and `is_error(&self) -> bool` reports
  whether it is a drift or unattributed state.
- **`schemas_frontmatter`** (`../schemas_frontmatter`): `parse_frontmatter(raw: &str) ->
  Result<ParsedPrompt, FrontmatterError>` parses a prompt's frontmatter. `ParsedPrompt` has
  a public field `frontmatter: Frontmatter`, and `Frontmatter` has public fields `module:
  String` and `targets: Vec<String>`. `FrontmatterError` is an enum whose variants are
  `MissingFrontmatter`, `InvalidYaml(serde_yaml::Error)`, `EmptyModule`, and
  `InvalidTestField { test_name: String, field: &'static str }`.

The prompt-file aliases are resolved through `paths_core`'s lock reader
(`load_prompt_aliases(lock_path)`), which survives the store migration unchanged and never
fails; call it exactly as the pre-store shell did.

## The frontmatter error contract

`parse_frontmatter`'s own error `Display` rewords the messages the CLI's contract depends
on, so this module does not print that `Display`. Instead, when `parse_frontmatter` fails,
convert the `FrontmatterError` into exactly these message strings (the pinned observable
contract) and return it as the `Err`:

- `MissingFrontmatter` becomes:

        missing YAML frontmatter: a prompt file must start with a --- delimited block

- `InvalidYaml(inner)` becomes `invalid YAML frontmatter: {inner}` where `{inner}` is the
  inner `serde_yaml` error's `Display`.
- `EmptyModule` becomes:

        module must not be empty

- `InvalidTestField { field, .. }` becomes `{field} must be a mapping` where `{field}` is
  the variant's `field`.

## `run(root, observe, heal, recover) -> Result<i32, String>`

`run(root: &std::path::Path, observe: &dyn Fn(&str, &str) -> Result<Option<String>,
String>, heal: &dyn Fn() -> Result<u64, String>, recover: &dyn Fn() -> Result<(), String>)
-> Result<i32, String>`. Run status classification across all prompts. Proceed in exactly
this order.

1. Resolve the paths with `resolve_paths(root)` and open the store provider with
   `store_io::DiskProvider::open` over the resolved store root.

2. Run startup recovery with `recover()`, returning its `Err` unchanged on failure.

3. Heal moved files with `heal()`, returning its `Err` unchanged on failure. This records
   `move` events for any relocations; there is no map to write and no journal to append.
   The healed count is discarded (the command prints no heal summary), exactly as the
   pre-store command wrote no line for a heal.

4. Resolve the prompt aliases with `load_prompt_aliases(lock_path)`.

5. Discover the prompt files with `find_prompt_files(root, &aliases)`, returning the I/O
   error's display string on failure.

6. Check for duplicate module declarations. Build a list of `(raw, rel)` pairs by reading
   each discovered prompt file: attempt to read its contents, and when the read fails, skip
   that file (do not error); otherwise pair its contents with its path rendered relative to
   `root` by `rel_to`. Pass the collected pairs to `find_duplicate_module`; when it returns
   `Some(message)`, return `Err(message)` at once.

7. Classify each prompt. Track whether any prompt is in an error state, starting false. For
   each discovered prompt file, in order: render its path relative to `root` with `rel_to`;
   read its contents, returning the I/O error's display string on a read failure; parse its
   frontmatter with `parse_frontmatter`, converting a failure into the frontmatter-error
   message above and returning it as `Err`; classify it with `statusclass_io::classify_at_head`,
   passing the provider, `root`, the relative path, `frontmatter.module`,
   `frontmatter.targets`, and a per-module observer closure that forwards each target to
   `observe(module, target)`, returning its `Err` unchanged on failure. If the resulting
   entry `is_error`, set the error flag true. Print the entry's `line` on its own line.

8. Return `Ok(0)` when no prompt was in an error state, or `Ok(1)` when at least one was
   (the exit code is the error flag as an `i32`, false being 0 and true being 1).

## Tests to include

This shell is an I/O command pinned end-to-end by the status conformance scenarios, so it
declares no given/expect corpus. Its new store-era orchestration is nonetheless
unit-testable because every capability it cannot reach from a read handle is an injected
closure (`recover`, `heal`, `observe`) and the store is read through an in-memory
`store_reduce::ObjectProvider`. The crate carries these dedicated named tests, each
exercising exactly one behavior and none discharging another, over a `tempfile` `root`
holding a minimal prompt project and an in-memory provider (or a `DiskProvider` over a
seeded store root) built from the real upstream builders:

- **Recovery runs before healing and classification.** Inject `recover`, `heal`, and
  `observe` closures that each record their call into a shared ordered log; assert the log
  shows `recover` invoked before `heal` and `heal` before the first classification, the
  step order steps 2, 3, and 7 pin.
- **A recovery failure short-circuits.** Inject a `recover` closure returning
  `Err(message)`; assert `run` returns `Err(message)` verbatim and that `heal` and the
  classifier were never called.
- **A healing failure short-circuits.** Inject a `recover` closure returning `Ok(())` and
  a `heal` closure returning `Err(message)`; assert `run` returns `Err(message)` verbatim
  and that no prompt was classified.
- **The `(module, target)` observer adaptation.** Inject an `observe: Fn(&str, &str)`
  closure that records the `(module, target)` pairs it receives; assert that for each
  classified prompt the per-module closure `run` forwards to `statusclass_io::classify_at_head`
  invokes `observe(module, target)` with the prompt's own module and each of its declared
  targets, so the command's `(module, target)` seam adapts correctly into
  `statusclass_io`'s target-only `observe` seam.
- **Exit status after store-backed classification.** Over a seeded store and working tree
  in which every prompt is clean, assert `run` returns `Ok(0)`; over a seeded store and
  working tree in which at least one prompt is drifted or unattributed, assert `run`
  returns `Ok(1)`, the error flag folded to an `i32`.

Each test is a dedicated function named for the behavior it pins and asserts that behavior
verbatim, never a weaker `is_ok` or a shared table-driven loop standing in for a dedicated
case.

## Notes to the generator

Write no explanatory line or block comments in the generated code, and no doc comment on any
private item. The crate keeps its module-level `//!` summary. Every public function and every
public type carries a `///` doc comment restating its contract. Beyond the module summary and
these public-item doc comments the code carries no commentary of any kind. Use no em dashes
anywhere in the generated code, including inside string literals and doc comments; this
command shell prints no em-dash string of its own (the one em-dash-bearing status detail is
built inside `statusclass_io`, not here).
