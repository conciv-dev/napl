# The `napl blame` command

This module is the command shell for `napl blame`: git-blame-style line history for
a generated file. It reads the generation journal, then either prints a single gen's
summary, or blames a file line by line by reconstructing each line's origin from the
journal and the file's current contents. Every path reads the real filesystem, so
this is an **I/O shell**, not a pure module: it declares no given/expect corpus. Its
behavior is pinned by the conformance suite (the blame scenarios) and must match the
hand-written `cmd_blame.rs` byte for byte: the same printed lines, the same ordering,
and the same exit codes.

The one error-carrying I/O operation returns `Result<i32, String>` where the
`String` is the bare error message. The CLI shell that wraps this module maps that
string into its own error type unchanged: a journal-read failure is the string
`state_io` returns, and a file-read failure is the I/O error's display (`to_string`),
with no prefix or wrapping. Every user-facing `napl blame:` diagnostic is not an
error return: it is printed to standard output and the function returns an exit code.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned
by the toolchain. Leave it alone. Create this module as its own member crate in a
subdirectory named `cmd_blame_io/`: `cmd_blame_io/Cargo.toml` (package name
`cmd_blame_io`) and `cmd_blame_io/src/lib.rs`. Touch nothing outside `cmd_blame_io/`.
Ensure `cargo test` passes from the workspace root before finishing. Add no external
dependencies.

## Builds on other modules of this workspace

Use each module's public API. Do not reimplement its types or logic, and do not
depend on any hand-written crate.

- **`paths_core`** (`../paths_core`): `resolve_paths(root: &Path) -> NaplPaths`
  resolves the project paths; `NaplPaths` has a public field `journal_path: PathBuf`.
  `rel_to(root: &Path, path: &Path) -> String` renders a path relative to `root` in
  posix form.
- **`state_io`** (`../state_io`): `read_journal(journal_path: &Path) ->
  Result<(Vec<JournalEntry>, Vec<String>), String>` reads the journal into its valid
  entries and its skip-warnings.
- **`schemas_journal`** (`../schemas_journal`): `JournalEntry` is one journal record.
  `file_history(entries: &[JournalEntry], file_path: &str) -> Vec<BlameSourceEntry>`
  returns the per-gen history for one file path.
- **`blame`** (`../blame`): `BlameSourceEntry` is one file-history record, with public
  fields `gen: i64` and `prompt_diff: String`. `blame_file(history:
  &[BlameSourceEntry], current_content: &str) -> Vec<BlameLine>` attributes each line
  of the current content to the gen that last wrote it. `BlameLine` has public fields
  `line: usize` and `gen: i64`.
- **`blame_render`** (`../blame_render`): `format_blame_row(entry: &BlameLine) ->
  String` renders one blame row. `why_line(prompt_diff: &str) -> String` renders the
  one-line reason for a gen. `render_blame_gen(entries: &[JournalEntry], gen: i64) ->
  BlameGenRender` renders a single gen's summary; `BlameGenRender` has public fields
  `text: String` and `exit_code: i32`.

## The blame arguments

Define the public argument struct exactly as the caller constructs it, with a
lifetime for the borrowed file path:

    pub struct BlameArgs<'a> {
        pub file: Option<&'a str>,
        pub line: Option<usize>,
        pub gen: Option<i64>,
        pub verbose: bool,
    }

`file` is the generated file path (relative or absolute); `line` restricts output to
a single 1-based line; `gen` prints a single gen's summary instead of blaming a file;
`verbose` also shows the prompt edit that caused each line.

## Normalizing the file argument

Given `root` and a file string: build a path from the string; if it is absolute, use
it as is, otherwise join it onto `root`; then render it relative to `root` with
`rel_to`. Call this the relative path.

## `run(root, args) -> Result<i32, String>`

`run(root: &std::path::Path, args: &BlameArgs) -> Result<i32, String>`. Run blame.
Proceed in exactly this order.

1. Resolve the paths with `resolve_paths(root)`. Read the journal with
   `read_journal(journal_path)`, returning its `Err` string unchanged on failure.
   Print each skip-warning as its own line, in order.

2. If there are no journal entries, print exactly this line (it contains an em dash,
   and backticks around `napl gen`), and return `Ok(1)`:

        napl blame: no gen journal found — run `napl gen` to start recording line history.

3. If `args.gen` is `Some(gen)`, render it with `render_blame_gen(&entries, gen)`,
   print the render's `text` on its own line, and return `Ok` of the render's
   `exit_code`.

4. If `args.file` is `None`, print exactly this line and return `Ok(1)`:

        napl blame: provide a generated file path, or --gen <n>.

5. Normalize the file argument (as above) into the relative path. Compute the history
   with `file_history(&entries, &rel_path)`. If it is empty, print exactly this line
   with the relative path substituted (it contains an em dash), and return `Ok(1)`:

        napl blame: no journal history for {rel_path} — is it a generated file under .napl/src/?

6. Form the absolute path by joining `root` with the relative path. If it does not
   exist on disk, print exactly this line with the relative path substituted, and
   return `Ok(1)`:

        napl blame: file not found on disk: {rel_path}

7. Read the file's contents, returning the I/O error's display string on failure.
   Blame it with `blame_file(&history, &content)`, giving the blamed lines.

8. Select the rows to print: if `args.line` is `Some(line)`, keep only the blamed
   lines whose `line` equals it; otherwise keep every blamed line. If `args.line` is
   `Some(line)` and no rows were selected, print exactly this line with `line`, the
   relative path, and the total blamed line count substituted, and return `Ok(1)`:

        napl blame: line {line} is out of range for {rel_path} ({count} line(s)).

9. Print the selected rows. Keep a set of gen numbers already explained, starting
   empty. For each selected row in order: print `format_blame_row(row)` on its own
   line. Then, only when `args.verbose` is set and this row's `gen` is not already in
   the explained set, add its `gen` to the explained set, look up the history record
   whose `gen` equals this row's `gen` and take its `prompt_diff` (the empty string
   when there is no such record), and print exactly this line (four leading spaces
   before `why`), with the row's `gen` and `why_line(prompt_diff)` substituted:

        why (gen #{gen}): {why_line}

10. Return `Ok(0)`.
