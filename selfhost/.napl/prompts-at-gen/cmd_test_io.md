# The `napl test [target]` command

This module is the command shell for `napl test`: it runs a target's test command
without regenerating anything, streaming the command's output and passing through
its exit code. It resolves the target adapter, ensures the target's source
directory exists, prints the command it is about to run, spawns it, prints its
output, and returns its exit code. Every function touches the real filesystem or a
subprocess, so this is an **I/O shell**, not a pure module: it declares no
given/expect corpus. Its behavior is pinned by the conformance suite (the
test-passthrough scenario) and must match the hand-written `cmd_test.rs` byte for
byte: same printed lines, same ordering, same exit code.

The one error-carrying operation returns `Result<i32, String>` where the `String`
is the bare error message. The CLI shell that wraps this module maps that string
into its own error type unchanged, so the string must be byte-identical to what the
CLI already surfaces: an adapter-resolution failure is the resolver's own message,
and a directory-creation I/O failure is the I/O error's display (`to_string`), with
no prefix or wrapping.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned
by the toolchain. Leave it alone. Create this module as its own member crate in a
subdirectory named `cmd_test_io/`: `cmd_test_io/Cargo.toml` (package name
`cmd_test_io`) and `cmd_test_io/src/lib.rs`. Touch nothing outside `cmd_test_io/`.
Ensure `cargo test` passes from the workspace root before finishing. Add no external
dependencies.

## Builds on other modules of this workspace

Use each module's public API. Do not reimplement its types or logic, and do not
depend on any hand-written crate.

- **`targets`** (`../targets`): `get_adapter(name: &str) -> Result<TargetAdapter,
  String>` resolves a target's adapter (its `Err` is already the bare message).
  `TargetAdapter::test_command(&self, target_dir: &str) -> TestRunCommand` returns
  the test invocation. `TestRunCommand` has public fields `command: String` and
  `args: Vec<String>`.
- **`paths_core`** (`../paths_core`): `resolve_paths(root: &Path) -> NaplPaths`
  resolves the project paths; `NaplPaths` has a public field `src_dir: PathBuf`, the
  generated-source root.
- **`process_run`** (`../process_run`): `run_command(command: &str, args: &[String],
  cwd: &Path) -> RunOutput` spawns a command and captures it. `RunOutput` has public
  fields `output: String` (the merged captured output) and `code: i32` (the exit
  code).

## `run(root, target) -> Result<i32, String>`

`run(root: &std::path::Path, target: &str) -> Result<i32, String>`. Run the target's
test command and pass through its output and exit code. In order:

1. Resolve the adapter with `get_adapter(target)`. On failure, return `Err` carrying
   the resolver's message string unchanged.
2. Resolve the project paths with `resolve_paths(root)` and form the target directory
   by joining `src_dir` with `target`.
3. Create the target directory and all its parents. On an I/O failure, return `Err`
   carrying the I/O error's display string.
4. Ask the adapter for its test command with `test_command`, passing the target
   directory's string form.
5. Print exactly one line to standard output, a single `println!` of the form
   `running {command} {args} (in {dir})`, where `{command}` is the command, `{args}`
   is the command's arguments joined by a single space, and `{dir}` is the target
   directory's string form (its `to_string_lossy`).
6. Spawn the command with `run_command`, passing the command, its arguments, and the
   target directory as the working directory.
7. If the captured output is non-empty once its surrounding whitespace is trimmed,
   print it to standard output as a single `println!` of the output with its trailing
   whitespace removed (`trim_end`). If the trimmed output is empty, print nothing.
8. Return `Ok` of the captured exit code.
