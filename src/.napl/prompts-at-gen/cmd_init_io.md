# The `napl init` command

This module is the command shell for `napl init`: it scaffolds the `.napl` layout,
writes the lock and the empty map, drops the guard documents into each starter
target directory, writes an example prompt, merges the Claude deny rules, and
installs the pre-commit hook. Every function touches the real filesystem, so this
is an **I/O shell**, not a pure module: it declares no given/expect corpus. Its
behavior is pinned by the conformance suite (the init scenarios) and must match the
hand-written `cmd_init.rs` byte for byte: the same printed lines, in the same order,
and the same files written with the same contents and modes.

The error-carrying operations return `Result<i32, String>` where the `String` is
the bare error message. The CLI shell that wraps this module maps that string into
its own error type unchanged, so it must be byte-identical to what the CLI already
surfaces: an I/O failure is the I/O error's display (`to_string`), a
map-or-lock-write failure is the string those writers already return, with no prefix
or wrapping.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned
by the toolchain. Leave it alone. Create this module as its own member crate in a
subdirectory named `cmd_init_io/`: `cmd_init_io/Cargo.toml` (package name
`cmd_init_io`) and `cmd_init_io/src/lib.rs`. Touch nothing outside `cmd_init_io/`.
Ensure `cargo test` passes from the workspace root before finishing. Add no external
dependencies.

## Builds on other modules of this workspace

Use each module's public API. Do not reimplement its types or logic, and do not
depend on any hand-written crate.

- **`guard`** (`../guard`): the toolchain guard assets. `GUARD_DOC: &str` is the
  guard document written into every target directory; `GUARD_FILE_NAMES: [&str; 2]`
  is the pair of guard file names (`AGENTS.md`, `CLAUDE.md`); `PRE_COMMIT_HOOK: &str`
  is the pre-commit hook script; `PRE_COMMIT_HOOK_LINE: &str` is the line a user adds
  to an existing hook. `merge_claude_settings(existing: Option<&str>) ->
  SettingsMergeResult` decides how to update `.claude/settings.json`.
  `SettingsMergeResult` has public fields `action: SettingsMergeAction` and `content:
  Option<String>`. `SettingsMergeAction` is an enum with variants `Create`, `Update`,
  `Unchanged`, and `Manual`. `claude_settings_snippet() -> String` is the deny-rule
  snippet printed for the `Manual` case.
- **`schemas_map`** (`../schemas_map`): `empty_map() -> NaplMap` builds the empty
  default module map.
- **`schemas_lock`** (`../schemas_lock`): `DEFAULT_MODEL: &str` is the default model
  string named in the lock-creation line.
- **`targets`** (`../targets`): `starter_targets() -> Vec<&'static str>` is the set of
  target directories `init` scaffolds, in order.
- **`fsutil_io`** (`../fsutil_io`): `exists(path: &Path) -> bool` tests a path;
  `read_opt(path: &Path) -> std::io::Result<Option<String>>` reads a file returning
  `Ok(None)` when absent; `write(path: &Path, content: &str) -> std::io::Result<()>`
  writes a file creating parent directories; `set_mode(path: &Path, mode: u32) ->
  std::io::Result<()>` sets a file's mode; `EXEC_MODE: u32` is the executable mode for
  the hook.
- **`paths_core`** (`../paths_core`): `resolve_paths(root: &Path) -> NaplPaths`
  resolves the project paths. `NaplPaths` has public fields `ir_dir: PathBuf`,
  `src_dir: PathBuf`, `examples_dir: PathBuf`, `lock_path: PathBuf`, and `map_path:
  PathBuf`.
- **`state_io`** (`../state_io`): `default_lock() -> HlLock` builds the default lock;
  `write_lock(lock_path: &Path, lock: &HlLock) -> Result<(), String>` writes it;
  `write_map(map_path: &Path, map: &NaplMap) -> Result<(), String>` writes the map.

## Path display

Every printed path is rendered by its `to_string_lossy` into an owned `String`. Call
this rendering `display`. All the `create` / `exists` / `update` / `note` lines below
print that lossy rendering of the path.

## The example prompt

`init` writes this exact prompt as the starter example. It is a single string
constant, reproduced here verbatim (it ends with a trailing newline, uses two-space
YAML indentation, and contains no tab characters):

    ---
    module: greeting
    deps: []
    targets: [typescript]
    tests:
      - name: greets by name
        given: { name: World }
        expect: { message: "Hello, World!" }
      - name: trims surrounding whitespace
        given: { name: "  Ada  " }
        expect: { message: "Hello, Ada!" }
    ---
    # Greeting

    Expose a `greet` function that takes a person's name and returns a friendly
    greeting message.

    - The greeting has the form `Hello, <name>!`.
    - Leading and trailing whitespace in the name is trimmed before use.
    - An empty or whitespace-only name is rejected with an error.

## The write-if-absent helper

A helper writes a file only when it is missing, printing which happened. Given a
path and contents: if the path `exists`, print one line `exists  {display}` (the word
`exists`, two spaces, the displayed path) and do nothing else. Otherwise `write` the
contents (propagating an I/O error as its display string) and print one line `create
{display}` (the word `create`, two spaces, the displayed path). In both the `exists`
and `create` lines the label is followed by exactly two spaces.

## `run(root) -> Result<i32, String>`

`run(root: &std::path::Path) -> Result<i32, String>`. Scaffold the project. Resolve
the paths with `resolve_paths(root)`, then proceed in exactly this order, printing as
described. Return `Ok(0)` at the end. Any I/O error along the way is returned as its
display string; a lock or map write failure is returned as the string that writer
returns.

1. **Create the base directories.** Create `ir_dir`, then `src_dir`, then
   `examples_dir`, each with all parents. Print nothing for these.

2. **The lock.** If `lock_path` `exists`, print `exists  {display(lock_path)}`.
   Otherwise `write_lock(lock_path, &default_lock())`, then print, as a single line,
   `create  {display(lock_path)} (model: {DEFAULT_MODEL}, backend: claude-cli)` where
   `{DEFAULT_MODEL}` is the `guard`/lock default-model constant and `claude-cli` is
   literal.

3. **The map.** If `map_path` `exists`, print `exists  {display(map_path)}`.
   Otherwise `write_map(map_path, &empty_map())`, then print `create
   {display(map_path)}` (label, two spaces, path).

4. **The guard documents.** For each target from `starter_targets()` in order: form
   the target directory by joining `src_dir` with the target name and create it with
   all parents. Then for each name in `GUARD_FILE_NAMES` in order, use the
   write-if-absent helper to write `GUARD_DOC` to that directory joined with the name.

5. **The example prompt.** Use the write-if-absent helper to write the example prompt
   string to `examples_dir` joined with `greeting.napl`.

6. **The Claude deny rules.** Form the settings path by joining `root` with `.claude`
   then `settings.json`. Read it with `read_opt` (propagating an I/O error as its
   display string) and call `merge_claude_settings` on its contents as an
   `Option<&str>`. Then match the result's `action`:
   - `Create`: if the result carries `content`, create the `.claude` directory under
     `root` (all parents), `write` that content to the settings path, and print one
     line `create  {display(settings_path)} (deny Edit on .napl/src/**)`.
   - `Update`: if the result carries `content`, `write` that content to the settings
     path and print one line `update  {display(settings_path)} (added deny rule for
     .napl/src/**)`.
   - `Unchanged`: print one line `exists  {display(settings_path)} already denies
     edits to .napl/src/**`.
   - `Manual`: print one line whose text is exactly the following (it contains an em
     dash between `merged` and `add`), with `{display(settings_path)}` substituted for
     the path, then print `claude_settings_snippet()` on the next line:

        note: {path} exists but could not be safely merged — add this to it yourself:

7. **The pre-commit hook.** Find the git directory by walking up from `root`: at each
   directory, if joining it with `.git` is a directory, that is the git directory;
   otherwise ascend to the parent, stopping when there is no parent or the parent
   equals the current directory. Then:
   - If no git directory was found, print exactly this single line (it contains an em
     dash after `found`), and stop the hook step:

        note: no .git directory found — skipping pre-commit hook install (run napl init again after git init)

   - Otherwise form the hooks directory by joining the git directory with `hooks`, and
     the hook path by joining that with `pre-commit`. If the hook path `exists`, print
     one line of exactly this form and stop the hook step (`{PRE_COMMIT_HOOK_LINE}` is
     the guard constant, wrapped in straight double quotes):

        exists  {hook_path} — leaving it untouched; add "{PRE_COMMIT_HOOK_LINE}" to it to gate commits on drift

     (the displayed hook path, then a space, an em dash, and the rest.) Otherwise
     create the hooks directory (all parents), `write` `PRE_COMMIT_HOOK` to the hook
     path, `set_mode` it to `EXEC_MODE`, and print one line `create  {hook_path} (runs
     napl status; blocks commits on drift)`.

8. **The closing lines.** Print these two lines, each a single `println!`, verbatim
   (neither contains an em dash; the first contains straight double quotes around
   `napl gen <target>`):

        initialized. Next: edit a *.napl prompt, then run "napl gen <target>" (e.g. napl gen typescript).
        gen runs a coding agent that writes the source directly, then derives the IR and attribution.

   Then return `Ok(0)`.
