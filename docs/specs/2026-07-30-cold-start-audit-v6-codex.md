# `napl` cold-start usability audit

Scope: black-box use of the `napl` binary only, in a fresh current directory. I did not search the web or read source code, generated guidance files, or documentation directories. Exit codes below are included where they clarify behavior. File edits made directly by me are called out between commands; they are not shell commands.

## Numbered command log

1. **helpful** — `napl --help`
   Returned valid JSON, a complete command registry, one-line summaries, and usage shapes. It did not provide a cold-start sequence.

2. **helpful** — `napl init`
   Created `.napl/store` and, crucially, returned a minimal prompt, its required `.napl` extension, and an explicit five-command first-run sequence. I did not open the guidance files it also created.

3. **helpful** — `printf '%s\n' '%s' '---' 'module: tiny' 'deps: []' 'roots: [tiny]' 'targets: [rust]' '---' 'Implement a tiny Rust function \`pub fn add_one(value: i32) -> i32\` that returns \`value + 1\`.' | napl write tiny.napl`
   My accidental extra literal `%s` made the prompt invalid. `napl write` refused atomically with exit 29 and the precise diagnostic `missing opening frontmatter fence`.

4. **helpful** — `printf '%s\n' '---' 'module: tiny' 'deps: []' 'roots: [tiny]' 'targets: [rust]' '---' 'Implement a tiny Rust function \`pub fn add_one(value: i32) -> i32\` that returns \`value + 1\`.' | napl write tiny.napl`
   Wrote the corrected prompt successfully and clearly reported `applied: true`.

5. **helpful** — `napl check tiny.napl`
   Returned `valid: true` and an empty findings list.

6. **helpful** — `napl status --module tiny`
   Gave the exact first output path (`src/tiny.rs`), ownership glob, tool-derived `src/lib.rs`, target, and state (`tracked: false`, `pending: true`).

   Non-command action: wrote `src/tiny.rs` with `pub fn add_one(value: i32) -> i32 { value + 1 }`.

7. **helpful** — `napl add --module tiny`
   Staged the module and returned the record path and target.

8. **helpful** — `napl commit`
   Installed `src/tiny.rs`, derived `src/lib.rs`, and returned transition, receipt, and head IDs.

9. **helpful** — `napl status --module tiny`
   Definitive success evidence: `tracked: true`, `drift: false`, `pending: false`, attribution `fresh`.

10. **helpful** — `napl edit --help`
    Explained the full JSON shape for `--ref`, allowed directions, inclusive one-based line ranges, and supplied an example.

11. **helpful** — `napl edit src/tiny.rs --old-string 'value + 1' --new-string 'value.saturating_add(1)' --ref '{"direction":"code_to_prompt","module":"tiny","file":"src/tiny.rs","lines":[1,3],"promptLines":[1,1],"note":"Preserves the prompt contract while avoiding overflow panics."}'`
    Applied the edit, recorded the complete reference and note, and explicitly said the file would remain drift until the module was committed.

12. **helpful** — `napl status --module tiny`
    Showed `drift: true`, `staleReferences: 1`, and `tracked: true`.

13. **helpful** — `napl diff rust`
    Printed a concise patch showing `value + 1` changing to `value.saturating_add(1)`.

14. **confusing** — `napl commit`
    Returned success exit status but `installed: 0`, empty order, and empty outcomes. Despite command 11 saying the edit remained drift “until ... committed,” it did not say an intervening `add` was necessary.

15. **helpful** — `napl add --module tiny`
    Staged the edited output.

16. **helpful** — `napl commit`
    Installed the edit with fresh attribution and a new transition.

17. **helpful** — `napl status --module tiny`
    Confirmed `tracked: true`, `drift: false`, `pending: false`, `staleReferences: 0`.

   Non-command action: changed the prompt’s opening `---` fence to `--`.

18. **helpful** — `napl check tiny.napl`
    Exited 1 and identified line 1, `missing opening frontmatter fence`, with teaching text and a complete valid example.

   Non-command action: restored the prompt’s opening `---` fence.

19. **helpful** — `napl check tiny.napl`
    Confirmed the healed prompt with `valid: true` and no findings.

   Non-command action: broke Rust by removing the closing `)` from `value.saturating_add(1)`.

20. **harmful** — `napl lint rust`
    Reported no findings and `filesScanned: 0`, despite a tracked, owned `.rs` file being present and malformed.

21. **confusing** — `napl add --module tiny`
    Refused before syntax checking because the prior line reference could not be transported. The diagnostic was detailed, but it made a syntax check depend on first learning attribution repair.

22. **helpful** — `napl add --help`
    Fully documented the attribution-map YAML, including `whole` ranges, and explained `--check`.

   Non-command action: created `attribution.yml`, mapping the whole Rust file to prompt body line 1 with a note.

23. **harmful** — `napl add --module tiny --attribution attribution.yml --check`
    Returned `would-stage` and claimed the parse gate had judged syntax, even though the Rust had an unmatched parenthesis.

   Non-command action: made the Rust still more obviously invalid with `this is not Rust !!!`.

24. **harmful** — `napl add --module tiny --attribution attribution.yml --check`
    Again returned `would-stage` and claimed the syntax parse gate passed.

   Non-command action: replaced the entire Rust file with the unmistakably incomplete `pub fn {`.

25. **harmful** — `napl add --module tiny --attribution attribution.yml --check`
    Again returned `would-stage` and claimed syntax passed.

26. **harmful** — `napl add --module tiny --attribution attribution.yml`
    Actually staged the `pub fn {` candidate rather than rejecting invalid Rust.

27. **harmful** — `napl lint rust`
    Still reported no findings and `filesScanned: 0`.

   Non-command action: restored the valid three-line `add_one` implementation.

28. **confusing** — `napl status --module tiny`
    Reported a perfectly clean module even though an invalid staged record still existed.

29. **helpful** — `napl add --module tiny --attribution attribution.yml`
    Staged the restored valid file and returned its deterministic record path.

30. **helpful** — `napl commit --staged .napl/staging/tiny-43d0fb1e1a6f6117`
    Safely committed the specifically named valid record rather than the invalid staged record.

31. **helpful** — `napl blame src/tiny.rs`
    Proved line 2 came from transition `08e918…`, distinct from the original transition used by lines 1 and 3.

32. **helpful** — `napl check tiny.napl`
    Final prompt verification: `valid: true`, no findings.

33. **confusing** — `napl lint rust`
    Final output was clean but not meaningful for source syntax because it again said `filesScanned: 0`.

34. **helpful** — `napl status --module tiny`
    Final module evidence: `tracked: true`, `drift: false`, `pending: false`, `staleReferences: 0`, attribution `fresh`.

35. **helpful** — `napl gc`
    Revealed the invalid staged record that `status` hid: `.napl/staging/tiny-685911b89d5e52b6`.

36. **helpful** — `napl gc --apply`
    Removed the invalid staged record and unreachable objects created during the experiment.

## Task results

1. **PASS — first tracked module.** `tiny.napl` passes `napl check`; the hand-written `src/tiny.rs` was added and committed; `napl` derived `src/lib.rs`. Commands 9 and 34 report `tracked: true`, `drift: false`, and `pending: false`.

2. **PASS — edited code with prompt linkage.** Command 11 recorded a `code_to_prompt` reference from `src/tiny.rs` lines 1–3 to prompt body line 1, including the note “Preserves the prompt contract while avoiding overflow panics.” Commands 12 and 13 exposed the drift; commands 15–17 recorded and cleared it. Command 31 attributes the changed line to transition `08e918…`.

3. **FAIL — invalid prompt worked, invalid-code diagnosis did not.** The prompt failure appeared in command 18 and disappeared in command 19. For invalid code, three malformed forms were tried; commands 23–25 claimed they passed the syntax gate, command 26 staged the worst one, and lint scanned zero files in commands 20 and 27. The valid code was restored and the invalid stage removed, but the required code diagnostic never appeared.

## THE RANKED BLOCKER LIST

Ordered by when a new user encounters each obstacle:

1. **Top-level help lacks a cold-start path.** Missing affordance: show the `init → write/check → status → add → commit` quick start directly in `napl --help`, not only after mutation by `init`.

2. **The first source file must be authored outside `napl`.** Missing affordance: a scaffold command or `status`-supplied copy/paste template for the target language; `status` reveals only the path.

3. **`edit` says “until committed,” but commit alone is a silent no-op.** Missing affordance: say “run `napl add --module tiny`, then `napl commit`,” or have `commit` report actionable uncommitted drift rather than empty success.

4. **Editing an attributed region blocks `add` before the user can reach syntax validation.** Missing affordance: automatically refresh a reference captured by `napl edit`, or emit a ready-to-save attribution map/command rather than requiring the user to synthesize YAML from help.

5. **The advertised Rust parse gate accepts unmistakably invalid Rust.** Missing affordance: a functioning parser gate that rejects malformed `.rs` bytes and names the file, line, and malformed region as promised.

6. **`lint rust` silently scans zero source files.** Missing affordance: scan committed owned `.rs` files, or fail/warn when a tracked Rust target resolves to zero files.

7. **`status` hides staged records, including an invalid candidate.** Missing affordance: surface staged record count, paths, and whether each differs from the working tree; “clean” should not conceal pending staged state.

8. **Cleaning a stale stage requires discovering `gc`.** Missing affordance: an explicit `unstage` command or a cleanup suggestion from `status`/`add` when superseding a staged module record.

## Verdict

A stranger could probably create and track a first module today because `napl init` is unusually good at teaching the happy path, and its JSON diagnostics are precise when prompt parsing or attribution transport fails. They could not safely rely on the tool for Rust validation or state visibility: the claimed syntax gate accepted `pub fn {`, lint repeatedly scanned zero files, and status called the module clean while that invalid candidate remained staged. The core record/edit/blame workflow is learnable, but the silent commit no-op and false-positive syntax assurances make the current CLI unsafe for an unaided newcomer.
