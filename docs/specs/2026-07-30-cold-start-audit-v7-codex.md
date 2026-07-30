# `napl` cold-start usability audit

Scope: black-box use of the `napl` binary only, starting in an empty current directory. I did not search the web or read source code, generated documentation, or documentation directories. Exit codes below are included where they materially affect usability.

## Command log

1. `pwd` — **helpful**  
   Confirmed that all work was occurring inside the required current directory.

2. `ls -la` — **helpful**  
   Confirmed the directory was genuinely empty.

3. `napl --help` — **neutral**  
   It exposed the full command registry and terse usage as machine-readable JSON, but gave no introductory workflow.

4. `napl init` — **helpful**  
   This was the best cold-start affordance: it created `.napl/store`, printed a valid minimal prompt, named the `.napl` extension, and gave an ordered five-command first-module workflow.

5. `napl write tiny.napl <<'EOF' ... EOF` — **helpful**  
   Created a prompt for module `tiny`, target `rust`, specifying `add_one(i32) -> i32`; output clearly said it was applied but not recorded.

6. `napl check tiny.napl` — **helpful**  
   Returned `valid: true` with an empty `findings` array.

7. `napl status --module tiny` — **helpful**  
   Explained the concrete first output path (`src/tiny.rs`), owned glob (`src/**`), generated projection (`src/lib.rs`), target, and untracked/pending state.

8. `mkdir -p src` — **neutral**  
   Required ordinary filesystem preparation; `napl write` did not advertise whether it would create missing parent directories.

9. `napl write src/tiny.rs <<'EOF' ... EOF` — **helpful**  
   Wrote the Rust implementation and clearly reported that it was applied but not recorded.

10. `napl add --module tiny` — **helpful**  
    Staged the module and returned the exact staging-record path.

11. `napl commit` — **helpful**  
    Installed `src/tiny.rs`, derived `src/lib.rs`, and returned a successful transition, head, receipt, and fresh attribution.

12. `napl status --module tiny` — **helpful**  
    Proved the first module was `tracked: true`, `drift: false`, `pending: false`, with fresh attribution.

13. `napl edit --help` — **helpful**  
    Precisely documented the JSON shape for `--ref`, valid directions, required fields, 1-based inclusive line pairs, and a complete example.

14. `napl edit src/tiny.rs --old-string 'value + 1' --new-string 'value + 2' --ref '{"direction":"code_to_prompt","module":"tiny","file":"src/tiny.rs","lines":[1,3],"promptLines":[1,1],"note":"intentional audit edit; compared with the prompt requirement"}'` — **helpful**  
    Applied the edit and recorded the reference and note. It explicitly warned that the file remained working-tree drift until the module was committed.

15. `napl status --module tiny` — **helpful**  
    Showed `drift: true`, `tracked: true`, and `staleReferences: 1`.

16. `napl diff rust` — **helpful**  
    Rendered a clean unified diff showing `value + 1` changing to `value + 2`.

17. `napl blame src/tiny.rs` — **confusing**  
    It showed only the committed `value + 1`, not the working-tree edit or newly recorded reference, without calling out that blame ignores drift.

18. `napl commit` — **confusing**  
    Despite the edit command saying drift would remain “until module `tiny` is committed” and returning a staging-looking path, commit silently performed no work: `installed: 0`, empty order and outcomes.

19. `napl add --module tiny` — **helpful**  
    Revealed the missing step by staging a new module record.

20. `napl commit` — **helpful**  
    Successfully installed the edited output as transition `f7e18a...`.

21. `napl edit tiny.napl --old-string 'targets: [rust]' --new-string 'targets: rust'` — **helpful**  
    Safely refused to create an invalid prompt, exited 29, and diagnosed `expected a flow sequence, found "rust"`.

22. `sed -i '' 's/targets: \[rust\]/targets: rust/' tiny.napl` — **neutral**  
    Direct filesystem editing was necessary to leave the prompt invalid long enough to test `napl check`, because `napl edit` correctly prevented the bad state.

23. `napl check tiny.napl` — **helpful**  
    Exited 1 and reported a structured finding at line 5: `expected a flow sequence, found "rust"` with `valid: false`.

24. `sed -i '' 's/targets: rust/targets: [rust]/' tiny.napl` — **neutral**  
    Restored the valid sequence syntax.

25. `napl check tiny.napl` — **helpful**  
    Proved healing: `valid: true`, with no findings.

26. `napl edit src/tiny.rs --old-string '    value + 2' --new-string '    let = ;'` — **neutral**  
    Applied deliberately invalid Rust, but without a reference it merely said `recorded: false`; this is consistent but easy to miss.

27. `napl lint rust` — **confusing**  
    Correctly found a `source-parse-error` at line 2 and identified malformed text `let =`, but exited 0 despite the error. It also mixed in a graph-level `unconsumed-surface-entry` warning.

28. `napl edit src/tiny.rs --old-string '    let = ;' --new-string '    value + 2'` — **helpful**  
    Restored valid Rust using an exact replacement.

29. `napl lint rust` — **helpful**  
    Proved source healing: `sourceSyntax.findings` was empty. The unrelated graph warning remained, explicitly labeled diagnosis-only.

30. `napl log --module tiny` — **helpful**  
    Showed three transitions and `referenceCount: 1` on the edit transition, then explicitly told how to inspect its full reference.

31. `napl show 1b1473f1838f38fc71f504d6190b001a501a6995079d5dc1ebd19535e9d8bc86` — **helpful**  
    Displayed the persisted `code_to_prompt` reference, prompt/code line ranges, hashes, and the exact note linking the edit to the prompt.

32. `napl status --module tiny` — **helpful**  
    Final proof: `tracked: true`, `drift: false`, `pending: false`, `staleReferences: 0`, attribution `fresh`.

## Task results

1. **PASS — first working module.**  
   `tiny.napl` is a valid prompt; `src/tiny.rs` contains the hand-written Rust function; commit derived `src/lib.rs`. Command 12 proved the initial successful state, and command 32 proves the final state is tracked and clean: `tracked: true`, `drift: false`, `pending: false`.

2. **PASS — edited code recorded with a prompt link.**  
   Command 14 changed the implementation from `value + 1` to `value + 2`, captured a `code_to_prompt` reference for `src/tiny.rs` lines 1–3 to normalized prompt line 1, and attached the note `intentional audit edit; compared with the prompt requirement`. Commands 15–16 visibly showed drift. Commands 19–20 committed it. Commands 30–31 proved the reference and note persisted.

3. **PASS — invalid prompt and invalid code diagnosed, then healed.**  
   Prompt: command 23 returned `valid: false`, line 5, then command 25 returned `valid: true` with no findings. Code: command 27 reported `source-parse-error` at `src/tiny.rs:2`, then command 29 showed `sourceSyntax.findings: []`. Final status in command 32 is clean.

## THE RANKED BLOCKER LIST

Ordered by when a new user encounters each obstacle:

1. **Top-level help is a command catalog, not a first-run guide.** Missing affordance: a human-readable “start here” flow or an explicit pointer to `napl init`. The JSON is comprehensive but makes the user infer initialization is step one.

2. **Help and normal output are raw JSON only.** Missing affordance: a default human presentation (with `--json` for automation), or at least concise explanatory text. A stranger must mentally parse dense nested objects for routine actions.

3. **Initialization creates three guidance files beyond the store.** Missing affordance: an up-front preview/confirmation or a minimal mode. The output explains ownership after writing them, but a cold user does not know these files will appear before running `init`.

4. **Parent-directory behavior is undiscoverable at the write step.** Missing affordance: state whether `napl write src/tiny.rs` creates `src`, or create parents automatically with a clear message. The surfaced workflow names the file but omits directory preparation.

5. **`write` uses “applied” while also saying “recorded: false.”** Missing affordance: a plain next-step hint such as “file written; run `napl add --module tiny`, then `napl commit`.” The state distinction is important but unexplained at the moment it matters.

6. **Reference line semantics require normalized prompt-body coordinates.** Missing affordance: a command that displays prompt text with accepted line numbers, or automatic reference construction from file spans. `edit --help` documents this well, but users still have to calculate a second coordinate system.

7. **`edit --ref` says the file remains drift “until ... committed,” but commit alone is a no-op.** Missing affordance: explicitly say “run `napl add --module tiny`, then `napl commit`,” avoid returning a misleading staging-looking path, or have `edit` create a commit-ready staged record.

8. **A no-op commit looks successful and offers no corrective hint.** Missing affordance: “nothing staged” plus the exact `napl add` command appropriate to detected drift.

9. **`blame` silently ignores working-tree drift.** Missing affordance: a visible warning that blame reflects committed content only, and either a `--working-tree` option or a pointer to `napl diff`/the reference transition.

10. **Invalid prompts cannot be retained through `napl edit`.** This is good safety, but the diagnostic test required an external editor. Missing affordance: none for ordinary operation; for inspection/testing, a `check`-only stdin mode would make diagnostics testable without bypassing the tool.

11. **Source parse errors do not produce a failing exit status.** Missing affordance: nonzero exit when `sourceSyntax.findings` contains errors, or a documented `--strict`/`--check` mode suitable for CI. This is the most operationally dangerous issue because automation can pass broken generated code.

12. **Lint combines syntax failure with graph diagnostics.** Missing affordance: severity fields and/or scope selection such as `--syntax-only`, so the decisive parse error is not mixed with a diagnosis-only unused-surface warning.

## Verdict

A determined stranger could use `napl` today, largely because `napl init` is exceptionally good: it reveals the prompt schema, file convention, placement plan, and exact first-module sequence without external documentation. Once initialized, `status`, `check`, `diff`, `log`, and `show` provide strong structured evidence and the reference model is thoughtfully documented. The experience is not yet comfortably self-guiding, though: raw JSON dominates, edit-to-commit guidance omits the required re-add step, blame hides drift, and—most seriously—lint exits successfully while reporting invalid source. It is usable interactively by a careful technical user, but unsafe to drop into an unfamiliar CI workflow without prior knowledge of those traps.
