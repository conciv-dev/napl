.prompt.md <<'EOF' … EOF`
- `napl status`
- `napl write .napl.md <<'EOF' … EOF`
- `napl status`

76. `napl watch --help`  
    Harmful: started a watcher instead of displaying help. I interrupted it.

77. `napl log`  
    Helpful: confirmed no commits and `head: null`.

78–84. Selection/path experiments:

- `napl prompt --module greeting`
- `napl prompt rust --module greeting`
- `napl add greeting.rs --module prompts/greeting.md`
- `napl write .napl/prompts/rust/greeting.md <<'EOF' … EOF`
- `napl status`
- `napl write napl/greeting.md <<'EOF' … EOF`
- `napl status`

85. `napl add greeting.rs --module greeting --prompt greeting.md`  
    Breakthrough: revealed the positional argument must be a candidate directory. The undocumented `--prompt` flag was accepted.

86. `napl add . --module greeting --prompt greeting.md`  
    Helpful: rejected `.napl` because path segments must begin with ASCII alphanumeric characters.

87. `napl write candidate/greeting.rs <<'EOF' … EOF`

88. `napl add candidate --module greeting --prompt greeting.md`  
    First appearance of the fatal empty placement-root error.

89–97. Candidate/root-shape brute force:

- `napl write greeting.md <<'EOF'` targeting `src/greeting.rs`
- `napl write candidate/src/greeting.rs <<'EOF' … EOF`
- `napl write candidate2/src/greeting.rs <<'EOF' … EOF`
- `napl add candidate2 --module greeting --prompt greeting.md`
- `napl write greeting.md <<'EOF'` with a nested `targets` mapping
- `napl check greeting.md`
- `napl write greeting.md <<'EOF'` targeting `src/greeting.rs`
- `napl write candidate3/greeting.rs <<'EOF' … EOF`
- `napl add candidate3 --module greeting --prompt greeting.md`

98. `napl add candidate3 --module greeting --prompt greeting.md --root src`  
    Confusing: apparent unknown flag silently ignored.

99–106. Frontmatter-key brute force:

- `napl write greeting.md <<'EOF'` with `root: src`
- `napl check greeting.md`
- `napl write greeting.md <<'EOF'` with `placement: src`
- `napl check greeting.md`
- `napl write greeting.md <<'EOF'` with `placement_root: src`
- `napl check greeting.md`
- `napl write greeting.md <<'EOF'` with `target_root: src`
- `napl check greeting.md`

Every guessed key was rejected as unknown.

107–129. Flag and target-shape brute force:

- `napl add candidate3 --module greeting --prompt greeting.md --placement-root src`
- `napl add candidate3 --module greeting --prompt greeting.md --target rust`
- `napl add candidate3 src --module greeting --prompt greeting.md`
- `napl write greeting.md <<'EOF'` targeting `src/`
- `napl check greeting.md`
- `napl add candidate2 --module greeting --prompt greeting.md`
- `napl add candidate3 --module greeting --prompt greeting.md --placement src`
- `napl write greeting.md <<'EOF'` with `path: src`
- `napl check greeting.md`
- `napl write greeting.md <<'EOF'` targeting `src/**`
- `napl add candidate2 --module greeting --prompt greeting.md`
- `napl add candidate3 --module greeting --prompt greeting.md --prefix .`
- `napl write src/greeting.md <<'EOF' … EOF`
- `napl add candidate2 --module greeting --prompt src/greeting.md`
- `napl write greeting.md <<'EOF'` targeting `rust`
- `napl add candidate3 --module greeting --prompt greeting.md`
- `napl write greeting.md <<'EOF'` with two targets
- `napl write candidate5/src/greeting.rs <<'EOF' … EOF`
- `napl write candidate5/src/other.rs <<'EOF' … EOF`
- `napl add candidate5 --module greeting --prompt greeting.md`
- `napl write greeting.md <<'EOF'` using module `src/greeting`
- `napl add candidate3 --module src/greeting --prompt greeting.md`
- `napl add -h`
- `napl add candidate3 --module greeting --prompt greeting.md --root`
- `napl write greeting.md <<'EOF'` targeting `./greeting.rs`
- `napl add candidate3 --module greeting --prompt greeting.md`

All placement-root flags and formats were explicit brute-force guesses. None worked.

130. `napl write auditws/seed <<'EOF' … EOF`

131. `napl init --root src` from `auditws`  
    Confusing: inherited the parent workspace and said already initialized.

132. `napl lint rust`  
    Returned no findings but explicitly said analysis was unreachable/refused.

No commit was possible.

## Task 2 — FAIL

I made the requested small edit:

```diff
-    "hello"
+    "hello, audit"
```

But because Task 1 never established a tracked module, the tool reported no drift, no diff, no provenance, and would not accept a note reference.

Commands:

1. `napl write candidate3/greeting.rs <<'EOF' … "hello, audit" … EOF`  
   Helpful: applied the edit; explicitly returned `recorded: false`.

2. `napl status`  
   Confusing: still showed no module, pending change, or drift.

3. `napl diff`  
   Slightly helpful: revealed a positional argument is required.

4. `napl diff candidate3/greeting.rs`  
   Confusing: returned an empty patch despite the edit.

5. `napl blame candidate3/greeting.rs`  
   Consistent but useless: returned no lines.

6. `napl notes candidate3/greeting.rs`  
   Helpful: revealed `notes add`.

7. `napl notes add candidate3/greeting.rs`  
   Helpful: revealed `--to`.

8. `napl notes add 'Changed greeting text to hello, audit.' --to candidate3/greeting.rs`  
   Helpful: revealed `--note`.

9. `napl notes add --to candidate3/greeting.rs --note 'Changed greeting text to hello, audit.'`  
   Failed because a working path is not an object name.

The tool offers references through notes, but only for already-created object names. It never explained how to obtain such an object during the failed setup.

## Task 3 — PARTIAL FAIL

### Prompt diagnostic: successfully caused and healed

Commands:

1. `napl write diagnostic.md <<'EOF'` containing `not frontmatter`
2. `napl check diagnostic.md`
3. `napl write diagnostic.md <<'EOF'` with valid frontmatter
4. `napl check diagnostic.md`

Observed diagnostic:

```json
{
  "detail": "missing opening frontmatter fence",
  "line": 1
}
```

After healing, `valid` became `true` with no findings.

### Code diagnostic: caused malformed code, but the tool refused analysis

Commands:

5. `napl write candidate3/greeting.rs <<'EOF'` containing `pub fn greeting( {`
6. `napl lint rust`
7. `napl check candidate3/greeting.rs`
8. `napl write candidate3/greeting.rs <<'EOF'` restoring valid Rust
9. `napl lint rust`

`napl lint rust` returned:

```json
{
  "findings": [],
  "unreachableAnalysis": "refused"
}
```

It returned exactly the same result before and after healing the Rust syntax.

`napl check candidate3/greeting.rs` merely treated the Rust file as a prompt and complained about missing frontmatter. That is not a code diagnostic.

I could not trigger staleness because staleness requires a successfully tracked/committed module, which Task 1’s placement-root failure prevented.

# THE RANKED BLOCKER LIST

Ordered by when a new user hits them.

1. **There is no functional global or subcommand help.**  
   `napl` lists names but not syntax. `napl add --help`, `napl write --help`, and `napl edit --help` emit generic usage or execute the command.  
   Missing affordance: `napl help`, `napl help add`, and conventional non-mutating `--help`.

2. **`napl init --help` mutates the workspace.**  
   This is catastrophic. Seeking help initialized the store with defaults I could neither inspect nor change.  
   Missing affordance: help must exit without mutation; init should preview or confirm defaults.

3. **Unknown flags are silently accepted or ignored.**  
   `--content`, `--root`, `--placement`, `--placement-root`, `--prefix`, and others did not produce “unknown option.”  
   Missing affordance: strict argument parsing with an explicit list of valid flags and nearest-name suggestions.

4. **`write` does not say that content comes from stdin.**  
   An empty-stdin invocation silently created an empty file. Extra positional content was ignored.  
   Missing affordance: `usage: napl write <path> < stdin`, plus refusal when stdin is empty unless `--empty` is explicit.

5. **Prompt syntax must be reverse-engineered one validation error at a time.**  
   I had to discover fences, `module:`, `targets:`, and YAML list indentation incrementally.  
   Missing affordance: one complete minimal prompt example in `napl init` output and in the first `check` error.

6. **Prompt validity and workspace discoverability are unexplained separate states.**  
   `napl check` said a prompt was valid while `status` showed no module and `add` said no prompt existed.  
   Missing affordance: `status --untracked`, with reasons such as “valid prompt, not registered.”

7. **`add` does not disclose what positional argument 1 represents.**  
   I reasonably supplied a generated file. Only an undocumented `--prompt` experiment finally revealed that the positional argument must be a candidate directory.  
   Missing affordance: exact usage such as  
   `napl add <candidate-directory> --module <name> --prompt <prompt-file>`.

8. **Candidate placement rules are opaque and apparently unusable for an empty root.**  
   Every candidate failed as outside placement root `""`, including root files, nested files, target-matching files, globs, and relative paths.  
   Missing affordance: print the calculated placement root, its source, an accepted candidate-tree example, and the offending comparison.

9. **Initialization defaults cannot be inspected or repaired.**  
   Re-running init only says `already_initialized`; it does not show configuration or provide a reconfigure command.  
   Missing affordance: `napl config show`, `napl config set placement-root …`, or `napl init --repair`.

10. **The manifest is mentioned but never named.**  
    `status` exposes `manifestDiagnostics`, but no command says where the manifest lives or how it is created. I brute-forced TOML, YAML, JSON, and hidden paths.  
    Missing affordance: name the manifest path in `init` and `status`, or provide `napl manifest init`.

11. **There is no discoverable cleanup/removal workflow.**  
    Cold-start guesses leave junk, and the command list contains no obvious `rm` or `remove`.  
    Missing affordance: `napl remove <path>` or transactional candidate staging that never pollutes the workspace.

12. **`status` can look perfectly clean while the workspace is unusable and full of untracked files.**  
    It continuously returned empty modules and pending arrays without mentioning the many files written through `napl` itself.  
    Missing affordance: report untracked prompts, candidates, malformed manifests, and files created by unrecorded writes.

13. **Code lint can silently refuse analysis while reporting zero findings.**  
    Malformed Rust and valid Rust both produced `findings: []` with `unreachableAnalysis: "refused"`. Zero findings is dangerously easy to misread as success.  
    Missing affordance: nonzero exit status and a direct explanation of what prerequisite made analysis unreachable.

14. **Diff and blame return empty success-shaped results for untracked files.**  
    The tool does not say “untracked” or “no baseline.”  
    Missing affordance: explicit state fields such as `tracked: false`, `reason: "no committed baseline"`.

15. **Notes require an object name, but object discovery is not connected to the error.**  
    A path is rejected, and the tool does not name the command that would resolve a path to an object.  
    Missing affordance: suggest `napl show`, `napl log`, or the exact object-resolution command with an example.

16. **Downstream workflows fail opaquely after setup failure.**  
    Without a committed module, drift, staleness, records, code diagnostics, and references cannot be meaningfully exercised.  
    Missing affordance: prerequisite-aware errors: “No tracked module exists; run this exact command sequence first.”

This tool’s cold-start experience is not merely under-documented. Its help behavior mutates state, its parser hides mistakes, and its core add workflow provides no recoverable path from a bad initialization default.
