> ORCHESTRATOR NOTE: this audit accidentally ran against a stale pre-wave-5 binary (release build not refreshed after the regen), so blockers 3, 8, 9, 11, 12, 13 partially test wave-4 behavior; wave-5 features (projection labeling, show references, per-side verdicts, sweep-on-success) verified present in the rebuilt binary afterward. The invalid-Rust findings (33-35) are binary-independent and stand. A corrected rerun follows as audit v5.

# `napl` cold-start usability audit

Scope: black-box use of the `napl` binary only, from an empty current
directory. I did not search the web, inspect source code, or read a
documentation directory. Files were created or edited directly between the
commands noted below; those filesystem edits were not shell commands.

## Numbered command log

1. `napl --help` — **helpful**  
   Returned machine-readable JSON with the complete command list, summaries,
   and usage forms, though no examples.

2. `napl init --help` — **neutral**  
   Confirmed that `init` has no flags, but added nothing beyond top-level help.

3. `napl init` — **helpful**  
   Created `.napl/store` and, unusually helpfully, returned a minimal prompt
   and a five-step first-module recipe.

   I then created `tiny.napl` from that example, specifying an `add_one(i32)`
   Rust function.

4. `napl check tiny.napl` — **helpful**  
   Reported `"valid": true` with an empty findings list.

5. `napl status --module tiny` — **helpful**  
   Revealed the otherwise-undocumented placement plan: owned glob `src/**`,
   derived projection `src/lib.rs`, target `rust`, and untracked/pending state.

   I then wrote the requested Rust source directly as `src/lib.rs`, following
   the projection path printed by `status`.

6. `napl add --module tiny` — **confusing**  
   Rejected the existing `src/lib.rs` with “owns nothing in the working tree”
   and suggested writing files or staging an explicit candidate directory.

7. `napl add tiny.napl` — **confusing**  
   Said no module owns the prompt and therefore it cannot be staged, despite
   the initialization recipe centering the prompt.

8. `napl write tiny.napl < tiny.napl` — **neutral**  
   Succeeded but reported `"recorded": false`, because writing identical bytes
   made no change; it did not clarify how prompt registration relates to add.

   I created an explicit candidate directory containing
   `candidate/src/lib.rs`.

9. `napl add candidate --module tiny` — **helpful**  
   Rejected `src/lib.rs` as a “derived projection” that “cannot be owned.” This
   finally established that the status projection is not where module code
   belongs.

10. `napl add --help` — **neutral**  
    Listed flags and terse meanings, but still gave no candidate-tree example
    or naming convention.

11. `napl status` — **neutral**  
    Showed no committed modules and `tiny` pending, without resolving the
    expected source filename.

    By inference, I replaced the candidate file with
    `candidate/src/tiny.rs`.

12. `napl add candidate --module tiny --check` — **helpful**  
    Reported `"outcome": "would-stage"`, confirming the inferred candidate
    layout without mutation.

13. `napl add candidate --module tiny` — **helpful**  
    Staged the module and named the staging record.

14. `napl commit` — **helpful**  
    Installed `src/tiny.rs`, derived `src/lib.rs`, and returned receipt,
    transition, head, and fresh-attribution evidence.

15. `napl status --module tiny` — **helpful**  
    Reported `tracked: true`, `drift: false`, `pending: false`, and fresh
    attribution: the first clean module.

16. `napl edit --help` — **helpful**  
    Explained that `--ref` accepts a JSON object and named its fields, but did
    not show the JSON shape until an error occurred.

17. `napl edit src/tiny.rs --old-string 'value + 1' --new-string 'value.saturating_add(1)' --ref '{"direction":"code_to_prompt","module":"tiny","file":"src/tiny.rs","lines":[2,2],"promptLines":[6,7],"note":"Use saturating addition while preserving the prompt contract."}'` — **helpful**  
    Safely rejected the bad prompt range, explained that prompt line numbers
    address the normalized body (two lines), and printed a complete reference
    contract and example. It did not apply the edit.

18. `napl edit src/tiny.rs --old-string 'value + 1' --new-string 'value.saturating_add(1)' --ref '{"direction":"code_to_prompt","module":"tiny","file":"src/tiny.rs","lines":[2,2],"promptLines":[1,2],"note":"Use saturating addition while preserving the prompt contract."}'` — **helpful**  
    Applied the edit and reported `recorded: true`, fresh attribution, receipt
    `289edc…`, and transition `cfd826…`.

19. `napl blame src/tiny.rs` — **confusing**  
    Still displayed the old `value + 1` line and old transition, even though
    the preceding command said the new edit was applied and recorded.

20. `napl status --module tiny` — **helpful**  
    Made the actual state visible: tracked but `drift: true`, with two stale
    references.

21. `napl commit` — **confusing**  
    Tried to process the old staging record left after the successful initial
    commit and failed with `base-output-changed`; nothing had told the user
    that another commit was unnecessary or that stale staging remained.

22. `napl log --module tiny` — **helpful**  
    Showed both transitions in order, including the edit transition
    `cfd826…`.

23. `napl diff tiny` — **confusing**  
    Treated `tiny` as a target name and said it was untracked; the usage text
    calls the argument merely `<target>`.

24. `napl diff src/tiny.rs` — **confusing**  
    Also treated the path as a target name and said it was untracked.

25. `napl diff rust` — **helpful**  
    Finally showed the desired patch from `value + 1` to
    `value.saturating_add(1)` and reported the target tracked.

26. `napl show cfd8265a323c2332f685b98f02a031369085d743d3d94fe1b661795dc8dc2add` — **neutral**  
    Showed the edit transition object, but no human-readable reference/note.

27. `napl show 289edc068c3ea1a0fefefd47eb5e52284e56c2cb3b11ac0a54dcfc6b1e3814f7` — **neutral**  
    Showed the receipt and output manifest; the reference/note was not exposed
    here either.

28. `napl show 0bb7d9caa580bf5ef1a52743697d1c7bcc5739885c4bc3249a24ce981968717c` — **neutral**  
    Showed that the history event points to the edit transition, but again did
    not surface the reference text.

    I deliberately broke the prompt by changing `targets: [rust]` to the
    malformed `targets: [rust`.

29. `napl check tiny.napl` — **helpful**  
    Reported `valid: false`, file `tiny.napl`, line 4, and “expected a flow
    sequence, found `[rust`.”

    I restored the closing bracket.

30. `napl check tiny.napl` — **helpful**  
    Reported `valid: true` and no findings, proving the prompt diagnostic
    cleared.

    I then made `src/tiny.rs` syntactically invalid (`value +`) to probe code
    validation.

31. `napl add --module tiny --check` — **confusing**  
    Reported only that an existing attribution range could not be transported;
    it did not diagnose invalid Rust. I restored this file afterward.

    To isolate syntax validation from prior attribution, I created a fresh,
    valid `broken.napl` and an explicit candidate containing invalid Rust:
    `value *`.

32. `napl check broken.napl` — **helpful**  
    Confirmed the new prompt itself was valid.

33. `napl add candidate-bad --module broken --check` — **harmful**  
    Reported `"outcome": "would-stage"` for syntactically invalid Rust. A
    command described as running the “whole pipeline including the transport
    verdict” gave a false sense of safety.

34. `napl add candidate-bad --module broken` — **harmful**  
    Staged the invalid Rust successfully.

35. `napl commit --staged .napl/staging/broken-3e6bfeff558037df` — **harmful**  
    The guarded commit installed the invalid Rust and reported full success,
    fresh attribution, provenance, and semantic state.

36. `napl edit src/broken.rs --old-string 'value *' --new-string 'value * 2' --ref '{"direction":"code_to_prompt","module":"broken","file":"src/broken.rs","lines":[2,2],"promptLines":[1,2],"note":"Repair the incomplete multiplication expression to implement the prompt."}'` — **helpful**  
    Repaired the invalid expression and recorded the prompt reference
    successfully, though the tool had never diagnosed the invalid expression.

37. `napl status` — **confusing**  
    Showed both modules with fresh attribution but `drift: true` and two stale
    references each. Thus “fresh” attribution, stale references, and drift can
    coexist without an explanation of the intended next action.

## Task results

1. **PASS — first working module.** Evidence: command 14 installed
   `src/tiny.rs` and derived `src/lib.rs`; command 15 reported `tracked: true`,
   `drift: false`, `pending: false`, and fresh attribution.

2. **PASS — edited code recorded with a prompt link/drift.** Evidence: command
   18 reported `applied: true`, `recorded: true`, fresh attribution, and
   transition `cfd826…`; command 25 displayed the exact Rust drift. The
   supplied code-to-prompt note was accepted, although the inspection commands
   tried did not render it back to the user.

3. **FAIL — prompt break/heal passed; code break/heal did not.** Evidence:
   commands 29–30 showed the malformed-prompt diagnostic appear and disappear.
   Commands 33–35 accepted, staged, and committed syntactically invalid Rust as
   success. Command 36 healed the code, but no `napl` code diagnostic ever
   appeared, so the task's success condition was not met.

## THE RANKED BLOCKER LIST

Ordered by first encounter:

1. **JSON-only top-level help** — missing affordance: a human-oriented quick
   start with one complete prompt/candidate/commit example.
2. **The init recipe omits the candidate-tree naming convention** — missing
   affordance: explicitly say “put module `tiny` in
   `<candidate>/src/tiny.rs`; `src/lib.rs` is generated.”
3. **`status` presents `src/lib.rs` as a projection before explaining that it
   is forbidden candidate content** — missing affordance: label it clearly as
   derived/read-only and print the expected owned source path.
4. **A normal working-tree `src/lib.rs` yields “owns nothing”** — missing
   affordance: identify the file as a derived projection and point directly to
   the valid filename/layout.
5. **Prompt registration semantics are opaque** — missing affordance: explain
   why `napl write prompt < prompt` records nothing and whether prompts ever
   need staging.
6. **`add --help` lacks a candidate example** — missing affordance: show a
   minimal directory tree and a complete command.
7. **Reference line coordinates use normalized prompt-body lines** — missing
   affordance: document that convention and the full `--ref` JSON example in
   help before the user fails.
8. **`edit` says applied/recorded while `blame` shows old content** — missing
   affordance: distinguish committed baseline, working-tree result, and
   transition state in both outputs.
9. **Successful commits leave discoverable stale staging records** — missing
   affordance: consume/clear committed staging records or explain their
   lifecycle and provide a safe cleanup command.
10. **`diff <target>` does not define “target”** — missing affordance: state
    that the argument is the target name (`rust`), not a module or path, and
    list valid targets on error.
11. **Accepted references/notes are hard to inspect** — missing affordance: a
    direct command or `show`/`log` view that renders reference endpoints and
    note text.
12. **Attribution transport errors mask code validation** — missing
    affordance: aggregate independent diagnostics instead of stopping at the
    first provenance issue.
13. **No Rust syntax validation at dry-run or guarded commit** — missing
    affordance: a target-specific validation gate, or an explicit warning that
    `--check` and `commit` verify records/provenance only and do not validate
    generated code.
14. **Fresh attribution can coexist with drift and stale references** —
    missing affordance: explain these dimensions and print one actionable next
    command.

## Verdict

A persistent stranger could create a module today, but only by reverse
engineering conventions from errors: the init output is a promising start,
yet it points at a derived file the user is forbidden to own and never shows
the required candidate layout. Recording edits is similarly discoverable only
after a failed reference attempt, while state words such as “fresh,” “stale,”
and “drift” conflict without guidance. Most seriously, the tool's dry-run and
guarded commit both bless syntactically invalid Rust, so a stranger cannot
safely interpret success as working generated code. In its current form,
`napl` is usable by a determined expert as a record/provenance system, but not
as a trustworthy cold-start CLI for ordinary users.

