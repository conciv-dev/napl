# Subprocess orchestration and the gen lock

This module is the CLI's subprocess seam: it spawns the coding agent and the LLM
client, runs the target's test command, probes that a program exists on `PATH`,
and holds the single-writer gen lock file. Every function shells out to a real
binary or touches the real filesystem, so it is an **I/O shell**, not a pure
module, it declares no given/expect corpus. Its behavior is pinned end-to-end by
the conformance suite (which puts deterministic stub binaries on `PATH`) and by
its own lock-file round-trip tests. Beyond the Rust standard library it depends
only on `serde`, `serde_derive`, and `serde_json`, which it uses to derive the
usage-capture record below and to parse the coding agent's JSON result envelope; it
adds no other external dependency and no sibling-crate dependency, so its `deps:`
frontmatter stays empty.

The error-carrying functions return `Result<T, String>` where the `String` is the
exact human-facing message; the CLI shell that wraps this module maps that string
into its own error type unchanged, so the message bytes below are load-bearing and
must be reproduced verbatim.

For every function that feeds input to a child process on its stdin, writing that
input is part of launching the child: a failure to write the input to the child's
stdin is never swallowed and never allows the function to go on to read the
child's output. Such a write failure returns the very same launch-failure error
the function returns when the spawn itself fails, with the write error's display
filling the same `{e}` slot as a spawn error would. `run_agent` and `run_codex`
share one internal stdin-feeding path, while `llm_complete` feeds its child on its
own completion path; each path carries its own dedicated broken-pipe test named
below, so a swallowed write error reintroduced on either path fails a test.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and
owned by the toolchain, leave it alone. Create this module as its own member
crate in a subdirectory named `process_run/`: `process_run/Cargo.toml` (package
name `process_run`) and `process_run/src/lib.rs`. Touch nothing outside
`process_run/`. Ensure `cargo test` passes from the workspace root before
finishing. Beyond `serde` (with the derive feature) and `serde_json`, add no
external dependencies; add no sibling-crate dependency at all.

The generated Rust carries zero ordinary code comments: no `//` line comments and
no `/* */` block comments anywhere, in runtime code or tests. The code must be
self-explanatory. Where a note earns its place it is a `///` or `//!`
doc-comment on an item only, matching the workspace convention; every other
explanation of how or why the code works is omitted rather than written as a
comment.

## `RunOutput`

A public struct with two public fields: `output: String` (the captured process
text) and `code: i32` (the process exit code). It is the uniform result of
running the coding agent or a command.

## `UsageRecord`

A public struct capturing what one model invocation reported about its own token
usage, cost, and timing, so a caller can record it instead of discarding it. It
derives `Debug`, `Clone`, `PartialEq`, `Eq`, `serde::Serialize`, and
`serde::Deserialize`. It is the raw per-invocation capture only: the attempt index
and the eventual gate outcome are NOT known here and are stamped on by the caller
that drives the attempt loop, never by this module. Public fields:

- `engine: String`: the coarse engine identifier that produced this record, set by
  the function that built it, `claude` for the coding agent and the completion,
  `codex` for the codex engine, `custom` for a custom agent command.
- `requested_model: String`: the model string this invocation was asked to run, the
  value passed in as the `model` argument; the empty string when the invocation
  takes no model (a custom command).
- `resolved_model: String`: the exact model id the engine reported actually running,
  read from the result envelope described below; the empty string when the engine
  reported none or the envelope could not be parsed.
- `input_tokens: u64`, `output_tokens: u64`, `cache_write_tokens: u64`,
  `cache_read_tokens: u64`: the four token counts the engine reported, each `0` when
  the engine reported no envelope.
- `cost_usd: Option<String>`: the cost the engine reported for this invocation, as a
  decimal string in US dollars, `None` when the engine reported none. It is a
  decimal string, never a floating-point number, so a downstream record's bytes stay
  stable; it is produced by reading the reported cost as a JSON number and taking
  that number's own string form, which introduces no display noise beyond what the
  engine reported.
- `duration_ms: u64`: the wall-clock milliseconds the engine reported for this
  invocation, `0` when none was reported.
- `num_turns: u32`: the number of model turns the engine reported, `0` when none was
  reported.

A record whose engine reported no parseable envelope carries the empty
`resolved_model`, all-zero token counts, `None` cost, and zero timing: an honest
"ran but reported nothing" record, never a fabricated one.

## The coding-agent JSON result envelope

The `claude` CLI, run with `--output-format json`, prints a single JSON object to
stdout describing the run. This module reads only the fields it needs and ignores
every other key, so unknown or added envelope keys never break parsing. The pinned
field spellings, verified against the installed CLI, are:

- top level: `result` (the agent's final text output, a string), `total_cost_usd`
  (a JSON number), `duration_ms` (a JSON number), `num_turns` (a JSON number).
- a nested `usage` object with `input_tokens`, `output_tokens`,
  `cache_creation_input_tokens`, and `cache_read_input_tokens`, each a JSON number.
- a nested `modelUsage` object keyed by model id; the resolved model id is that
  object's single key, or, when an entry carries a `canonicalModel` string, that
  string. When `modelUsage` is absent or empty the resolved model id is the empty
  string.

Map these into a `UsageRecord`: `input_tokens` from `usage.input_tokens`,
`output_tokens` from `usage.output_tokens`, `cache_write_tokens` from
`usage.cache_creation_input_tokens`, `cache_read_tokens` from
`usage.cache_read_input_tokens`, `duration_ms` from top-level `duration_ms`,
`num_turns` from top-level `num_turns`, `cost_usd` from top-level `total_cost_usd`
read as a JSON number and rendered as its string form (`None` when the key is
absent), and `resolved_model` from `modelUsage` as above. A missing numeric field
becomes `0`; a missing `usage` object makes all four token counts `0`. The agent's
text output for the caller's `RunOutput` is the envelope's `result` string.

Provide one internal helper that takes the captured stdout string plus the engine
name and requested model and returns `Option<(String, UsageRecord)>`: `Some` of the
`result` text and the fully populated record when the stdout parses as a JSON object
carrying this envelope, and `None` when the stdout does not parse as a JSON object
(for example a deterministic test stub that prints plain text, or any non-JSON
output). Each caller uses the `Some` result directly and, on `None`, falls back to
its own pre-existing stdout/stderr combine rule for the output text paired with a
reported-nothing `UsageRecord` (empty `resolved_model`, zero counts, `None` cost,
zero timing) for that caller's engine and requested model. This fallback keeps every
non-JSON caller, including the conformance stub binaries, byte-for-byte unchanged
while a real `claude` run yields a fully populated record. A reported-nothing
`UsageRecord` for a given engine and requested model is built by one small shared
constructor so the four all-zero fields are never spelled by hand at each call
site.

## `run_command(command, args, cwd)`

`run_command(command: &str, args: &[String], cwd: &std::path::Path) -> RunOutput`:
run `command` with `args` in directory `cwd`, with stdin connected to null and
stdout+stderr captured. On success, the `output` is stdout **immediately followed
by** stderr (the two lossy-UTF-8 streams concatenated with no separator between
them), and `code` is the process exit code, or `1` if the process reported no
code. If the process could not be spawned at all, return `RunOutput { output:
format!("\n{error}"), code: 1 }` (a leading newline then the spawn error's
display).

## `program_available(program)`

`program_available(program: &str) -> bool`: run `program --version` with stdout
and stderr discarded and return whether it launched and exited successfully. Any
spawn failure or non-success exit is `false`. This is the probe the shell uses to
check that a required CLI is installed.

## `run_agent(task, cwd, model, allowed_tools)`

`run_agent(task: &str, cwd: &std::path::Path, model: &str, allowed_tools:
&[String]) -> Result<(RunOutput, UsageRecord), String>`: run the `claude` CLI as a
coding agent and return both its result and the usage it reported. Spawn `claude` in
`cwd` with stdin, stdout and stderr piped, write `task` to its stdin, and wait for
it to finish. The arguments are, in order: `-p`, `--output-format`, `json`,
`--model`, `{model}`, `--no-session-persistence`, `--permission-mode`,
`acceptEdits`, `--allowedTools`, then every entry of `allowed_tools` appended in
order. The one difference from the prior contract is `json` in place of `text` as
the `--output-format` value, so the run reports its usage envelope. Capture stdout
and stderr as lossy UTF-8. Feed the captured stdout to the envelope helper with
engine `claude` and the requested `model`:

- On `Some((result_text, usage))`, the `output` is `result_text` and the returned
  `UsageRecord` is `usage`.
- On `None` (the stdout was not a JSON envelope, as with a plain-text stub), the
  `output` is the pre-existing combine, stdout when the trimmed stderr is empty
  otherwise `{stdout}\n{stderr}` (stdout, a newline, then stderr), and the returned
  `UsageRecord` is the reported-nothing record for engine `claude` and the requested
  `model`.

In both cases the `code` is the exit code or `1` if none. If the process cannot be
spawned, return the error string `failed to spawn the "claude" agent: {e}` where
`{e}` is the spawn error's display (no usage record accompanies a spawn failure,
because the error variant carries none).

## `run_codex(task, cwd, model)`

`run_codex(task: &str, cwd: &std::path::Path, model: &str) -> Result<(RunOutput,
UsageRecord), String>`: run the `codex` CLI in headless mode. Spawn `codex` in `cwd`
with the three streams piped, write `task` to stdin, wait, and capture as above. The
arguments are, in order: `exec`, `--full-auto`, `--model`, `{model}`. The codex
engine surfaces no usage envelope this module reads, so the `output` and `code` are
combined exactly as before (stdout alone when trimmed stderr is empty, else
`{stdout}\n{stderr}`; code or `1`) and the returned `UsageRecord` is the
reported-nothing record for engine `codex` and the requested `model`. On spawn
failure return `failed to spawn the "codex" agent: {e}`.

## `run_custom(task, cwd, command)`

`run_custom(task: &str, cwd: &std::path::Path, command: &[String]) ->
Result<(RunOutput, UsageRecord), String>`: run a user-supplied agent command
template. A custom command surfaces no usage envelope this module reads, so on
success it pairs its `RunOutput` with the reported-nothing `UsageRecord` for engine
`custom` and an empty requested model. If
`command` is empty, return the error string `the custom agent command is empty`.
Otherwise write `task` to a fresh temporary file named
`napl-agent-task-{pid}-{nanos}.txt` in the system temp directory, where `{pid}` is
the current process id and `{nanos}` is the current time in nanoseconds since the
Unix epoch (0 if the clock is before the epoch). If that write fails, return
`could not write the custom agent task file: {e}`. Then substitute placeholders in
every argument of `command`: replace `{task}` with the temp file's path and
`{dir}` with `cwd`'s path (both as lossy-UTF-8 strings). Spawn the first
substituted argument as the program with the remaining substituted arguments, in
`cwd`, with stdin null and stdout+stderr piped, and collect its output. Always
remove the temporary task file afterward (ignore any removal error). On success,
the `output` is the merged streams (stdout alone when trimmed stderr is empty,
else `{stdout}\n{stderr}`) and `code` is the exit code or `1`. On spawn failure
return `failed to spawn the custom agent "{program}": {error}` where `{program}`
is the first substituted argument.

## `llm_complete(model, system, user)`

`llm_complete(model: &str, system: &str, user: &str) -> Result<(String,
UsageRecord), String>`: run the `claude` CLI as a one-shot completion and return
both the completion text and the usage it reported. The arguments are, in order:
`-p`, `--output-format`, `json`, `--model`, `{model}`, `--no-session-persistence`;
and then, **only if** the trimmed `system` prompt is non-empty, `--system-prompt`
followed by `{system}`. The one difference from the prior contract is `json` in
place of `text` as the `--output-format` value, so the completion reports its usage
envelope. Spawn `claude` with no working-directory override, stdin, stdout and
stderr piped, write `user` to stdin, and wait. Capture stdout and stderr as lossy
UTF-8. If the process cannot be spawned, return `failed to spawn the "claude" CLI:
{e}`. If the exit code is non-zero, return `the "claude" CLI exited with code
{code}: {detail}` where `{detail}` is the trimmed stderr, or the literal `the claude
CLI produced no stderr output` when the trimmed stderr is empty. On a zero exit
code, feed the captured stdout to the envelope helper with engine `claude` and the
requested `model`:

- On `Some((result_text, usage))`, the completion text is `result_text`; if its
  trimmed form is empty, return `the "claude" CLI returned an empty response`,
  otherwise return `(result_text, usage)`.
- On `None` (the stdout was not a JSON envelope, as with a plain-text stub), the
  completion text is the raw (untrimmed) stdout; if the trimmed stdout is empty,
  return `the "claude" CLI returned an empty response`, otherwise return the raw
  stdout paired with the reported-nothing `UsageRecord` for engine `claude` and the
  requested `model`.

So this completion path can be tested against a chosen child without a live
`claude` on `PATH`, `llm_complete` builds the `claude` command described above and
then hands that already-built `std::process::Command` to an internal helper that
performs the rest: it spawns the command with stdin, stdout and stderr piped,
writes `user` to the child's stdin, waits, and applies the spawn-failure,
non-zero-exit, envelope-parsing, empty-response, and raw-stdout-fallback rules just
described, returning `(String, UsageRecord)` on success. The stdin write
lives inside that helper, and a broken-pipe write failure there returns the same
`failed to spawn the "claude" CLI: {e}` message, never swallowed, exactly as a
spawn failure does. `llm_complete` delegates to this helper and returns its result
unchanged; the message bytes are identical whether the command is built here or
handed in by a test.

## The gen lock

The gen lock is a single file whose contents are the holder's process id followed
by a newline (`{pid}\n`). It is the CLI's single-writer guard: only one `napl
gen` may run at a time against a working directory.

### `GenLock`

A public struct representing a held lock. It carries the lock file's path
internally. Its one public method, `release(&self)`, removes the lock file if it
still exists (ignoring any error).

### `is_alive(pid)`

`is_alive(pid: i32) -> bool`: return whether a process with the given id is
alive, by running `kill -0 {pid}` with output discarded and reporting whether that
command launched and exited successfully. This is the liveness probe used to
decide whether a lock held by another pid is stale. (There is no observable
scenario that spawns `kill` against a chosen live/dead pid directly, its contract
is pinned only transitively through lock contention, so reproduce this exact
`kill -0` probe rather than inventing a different liveness mechanism.)

### `acquire_gen_lock_with(lock_path, pid, is_alive)`

`acquire_gen_lock_with(lock_path: &std::path::Path, pid: i32, is_alive: &dyn
Fn(i32) -> bool) -> Result<GenLock, String>`: acquire the lock atomically, with
the process id and the liveness check injected (so tests are deterministic).
First ensure the parent directory of `lock_path` exists (recursively create it and
all ancestors when the parent component is non-empty). A failure to create the
parent directory aborts acquisition at once and is propagated as its bare error
display (the underlying I/O error's `to_string()`, with no added wrapping);
acquisition must never continue on to create the lock file after a
parent-directory failure, so a later error can never mask the real cause. Then try
to create the lock file **exclusively** (create-new, failing if it already
exists):

- If the create succeeds, write `{pid}\n` **through the file handle the exclusive
  create returned** and return the held `GenLock` only after that write has
  completed. This is the single-writer discipline for the create path: the holder
  pid is written through the same handle the exclusive create returned, never by
  dropping that handle and reopening the path, and the held `GenLock` is never
  returned before that write has completed, so the gap between creating the lock
  and populating it is kept as small as the file handle allows rather than widened
  by a reopen. A failure to write the pid is propagated as its bare error display.
- If the create fails because the file already exists, read the currently held pid
  from the file (its trimmed contents parsed as an `i32`; treat an unreadable or
  unparseable file as no held pid). If a held pid was read, it differs from `pid`,
  **and** `is_alive(held)` is true, the lock is held by a live other process,
  return the error string:

      another napl gen is already running (pid {held}); the lock {path} is held. Wait for it to finish or remove the lock if the process is gone.

  where `{path}` is `lock_path`'s lossy-UTF-8 string. Otherwise the lock is stale
  (no live holder, or held by this same pid): overwrite it with `{pid}\n`,
  propagating any write failure as its bare error display, and return the held
  `GenLock` (the lock is stolen).
- If the create fails for any other reason, return `could not acquire gen lock at
  {path}: {error}` where `{path}` is `lock_path`'s lossy string and `{error}` is
  the I/O error's display.

### `acquire_gen_lock(lock_path)`

`acquire_gen_lock(lock_path: &std::path::Path) -> Result<GenLock, String>`:
acquire the lock with the real process id and the real `is_alive` probe. The pid
is the current process id converted to `i32`, or `0` if it does not fit. Delegate
to `acquire_gen_lock_with`.

## Lock round-trip tests to include

Write the crate's own `#[cfg(test)]` tests against a unique temporary directory,
using an injected liveness closure:

- Acquiring at a fresh path with a dead-holder closure creates the file with
  contents `4242\n`, and after `release()` the file no longer exists.
- When the file already holds a **live** other pid (`9999\n`, liveness closure
  returns true), acquiring with pid `4242` returns an `Err` whose message contains
  `another napl gen is already running (pid 9999)`, and the lock file is left
  untouched (`9999\n`).
- When the file holds a pid whose holder is **dead** (`9999\n`, liveness closure
  returns false), acquiring with pid `4242` succeeds and overwrites the file with
  `4242\n`.
- When the file already holds this same pid (`4242\n`, liveness closure returns
  true), acquiring with pid `4242` succeeds and the file stays `4242\n`.
- A concurrency test that exercises the create/write boundary: several threads
  race to acquire the same fresh `lock_path`, each with a distinct pid and a
  liveness closure that reports every already-recorded holder as alive. Exactly
  one thread acquires the lock; every other thread observes a fully written holder
  pid, never an empty or unparseable lock file, and fails with the live-holder
  contention error. No two threads may both come away holding the lock.

## Subprocess stdin-write failure tests to include

Add a `#[cfg(test)]` test proving a broken stdin pipe is propagated, not swallowed,
on the agent-runner path. Drive the crate's internal stdin-feeding path (the one
`run_agent` and `run_codex` share) against a child that exits without ever reading
its stdin (for example a shell invoked to exit immediately), feeding an input
larger than the operating-system pipe buffer so the write to the now-closed pipe
must fail. Assert the call surfaces an error rather than a successful `RunOutput`.

Add a second `#[cfg(test)]` test that guards `llm_complete`'s own stdin write the
same way, because `llm_complete` reaches its child on a separate completion path
from the agent runners. Drive the internal completion helper `llm_complete`
delegates to, handing it a command for a child that exits without ever reading its
stdin (a shell invoked to exit immediately) together with a `user` input larger
than the operating-system pipe buffer, so the write to the now-closed pipe must
fail. Assert the call returns an `Err` rather than an `Ok` completion, so
reintroducing a swallowed write error on the completion path fails this test.
