# The `napl watch <target>` command

This module is the command shell for `napl watch`: toolchain-owned auto-compile.
Filesystem events on the prompt files are debounced into bursts; when a burst
settles, the same gen code path runs, scoped to the changed modules. A `--once`
mode is the deterministic seam: it runs a single gen pass over whatever is currently
pending and exits, so a scenario can pin the full output without racing real
filesystem events. Every path prints to the terminal or spawns work, so this is an
**I/O shell**, not a pure module: it declares no given/expect corpus. Its `--once`
output is pinned by the conformance suite (the watch-once scenario) and every printed
line must match the hand-written `cmd_watch.rs` byte for byte: the same lines in the
same order, with the same spacing and the same exit code.

The error-carrying entry points return `Result<i32, String>` where the `String` is
the bare error message. The CLI shell that wraps this module maps that string into
its own error type unchanged. The only error this module surfaces is whatever the
injected gen dispatch returns.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned
by the toolchain. Leave it alone. Create this module as its own member crate in a
subdirectory named `cmd_watch_io/`: `cmd_watch_io/Cargo.toml` (package name
`cmd_watch_io`) and `cmd_watch_io/src/lib.rs`. Touch nothing outside `cmd_watch_io/`.
Ensure `cargo test` passes from the workspace root before finishing. Add no external
dependencies.

## The injected seams

Three behaviors this command needs cannot be reached from this crate, so they are
passed in as function references, exactly the seam the other command shells use. This
module never links a filesystem-watcher library, never installs a signal handler, and
never calls the hand-written gen command directly.

- The gen dispatch is injected as `run_gen: &dyn Fn(Option<&str>) -> Result<i32,
  String>`. It runs one incremental gen pass for the given module scope (`None` means
  every pending module) through the exact gen code path, returning the gen exit code
  on success or the bare error string on failure.
- The raw filesystem-event source is injected as `poll_event: &dyn Fn(u64) ->
  WatchPoll`. Called with a timeout in milliseconds, it waits up to that long for the
  next batch of changed paths and reports one of three outcomes (below).
- The stop signal is injected as `running: &dyn Fn() -> bool`. It reports whether the
  watch should keep running; it becomes false when the user interrupts.

## The `WatchPoll` outcome

Define a public enum `WatchPoll` with exactly these variants, the three outcomes of
waiting for the next event batch:

- `Event(Vec<PathBuf>)`: a batch of changed paths arrived (its `PathBuf` list is the
  event's affected paths, possibly including non-prompt files).
- `Idle`: the wait timed out with no event; keep waiting.
- `Closed`: the event source is gone; stop watching.

## `run_once(root, target, module, run_gen) -> Result<i32, String>`

`run_once(root: &std::path::Path, target: &str, module: Option<&str>, run_gen: &dyn
Fn(Option<&str>) -> Result<i32, String>) -> Result<i32, String>`. The deterministic
single-pass mode. Print exactly one line to standard output:

        watch   {target} (once) — running gen for pending changes

then return the result of `run_gen(module)` unchanged (both its `Ok` exit code and
its `Err` string pass straight through). `root` is unused here beyond being the
project root the injected dispatch already closes over.

## `run_loop(root, target, module, debounce_ms, run_gen, poll_event, running) -> Result<i32, String>`

`run_loop(root: &std::path::Path, target: &str, module: Option<&str>, debounce_ms:
u64, run_gen: &dyn Fn(Option<&str>) -> Result<i32, String>, poll_event: &dyn Fn(u64)
-> WatchPoll, running: &dyn Fn() -> bool) -> Result<i32, String>`. The real watch
loop. Proceed in exactly this order.

1. Resolve the prompt aliases with `load_prompt_aliases(resolve_paths(root).lock_path)`.

2. Print exactly one line to standard output:

        watch   {target} — watching prompt files (debounce {debounce_ms}ms). Press Ctrl-C to stop.

3. Loop while `running()` is true. On each iteration, wait for an event with a fixed
   200-millisecond responsiveness poll, `poll_event(200)`, and branch on the outcome:

   - `Idle`: continue to the next iteration (this is the tick that lets a stop signal
     be noticed promptly).
   - `Closed`: break out of the loop.
   - `Event(paths)`: begin a new burst. Create an empty ordered set of changed paths
     (a `BTreeSet<PathBuf>`, so paths are deduplicated and processed in sorted order).
     Collect the batch's prompt paths into it (below). Then debounce: repeatedly wait
     with `poll_event(debounce_ms)`; while it returns `Event(next)`, collect that
     batch's prompt paths too, and if `running()` has become false, stop debouncing;
     on any other outcome (`Idle` or `Closed`), stop debouncing. After the burst
     settles, if the changed set is empty, continue to the next iteration; otherwise
     run gen for the changed paths (below).

4. After the loop ends, print exactly one line to standard output:

        watch stopped.

   and return `Ok(0)`.

### Collecting a batch's prompt paths

Given a batch of paths, the project root, the aliases, and the changed set to fill:
for each path in the batch, skip it when `is_ignored(path, root)` is true; otherwise
take its `to_string_lossy` name and, when `is_prompt_file(name, Some(aliases))` is
true, insert a clone of the path into the changed set. Pass the aliases to
`is_prompt_file` as a slice of string slices (borrow each alias as `&str`).

### Running gen for the changed paths

Given the changed set, the target, the module scope, and the injected `run_gen`:

1. Build an ordered set of module names (a `BTreeSet<String>`). For each path in the
   changed set, in order, print exactly this line to standard output (two spaces
   after `change`), where `{rel}` is `rel_to(root, path)`:

        change  {rel}

   Then read the file and, when it parses, record its declared module:
   attempt `std::fs::read_to_string(path)`, and on success attempt
   `parse_frontmatter(&raw)`; when both succeed, insert the parsed frontmatter's
   `module` into the module set. A read or parse failure is ignored (the path is still
   reported as changed, but contributes no module).

2. When the module scope is `Some(scope)`, retain only the module equal to `scope`,
   dropping the rest.

3. If the module set is now empty, return without running gen.

4. For each module in the set, in order, call `run_gen(Some(module))`. On an `Err`,
   print exactly one line to standard error, `napl: {error}`, where `{error}` is the
   returned string; on `Ok`, ignore the exit code. Continue to the next module either
   way.

## Builds on other modules of this workspace

Use each module's public API. Do not reimplement its types or logic, and do not
depend on any hand-written crate.

- **`watch_filter`** (`../watch_filter`): `is_ignored(path: &Path, root: &Path) ->
  bool` reports whether a path lies under a toolchain or version-control directory
  that must never trigger a rebuild.
- **`extensions`** (`../extensions`): `is_prompt_file(path: &str, aliases:
  Option<&[&str]>) -> bool` reports whether a path names a NAPL prompt file, honoring
  the configured aliases.
- **`paths_core`** (`../paths_core`): `resolve_paths(root: &Path) -> NaplPaths`
  resolves the project paths; `NaplPaths` has a public field `lock_path: PathBuf`.
  `rel_to(root: &Path, path: &Path) -> String` renders a path relative to `root` in
  posix form.
- **`schemas_frontmatter`** (`../schemas_frontmatter`): `parse_frontmatter(raw: &str)
  -> Result<ParsedPrompt, FrontmatterError>` parses a prompt. `ParsedPrompt` has a
  public field `frontmatter: Frontmatter`, and `Frontmatter` has a public field
  `module: String`.
- **`state_io`** (`../state_io`): `load_prompt_aliases(lock_path: &Path) ->
  Vec<String>` resolves the prompt-file aliases, never failing.
