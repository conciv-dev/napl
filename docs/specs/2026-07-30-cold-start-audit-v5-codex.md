# `napl` cold-start usability audit

Scope: I began with no product knowledge, used only the `napl` binary's help,
errors, and output, did not inspect source or documentation, and worked only in
the current directory. Direct file edits used to inject and heal deliberate
breakage are called out in the narrative; the numbered list below contains
every shell command run.

## Command log

1. **helpful** — `napl --help`  
   Returned machine-readable JSON listing all commands, summaries, and usage.

2. **helpful** — `napl init --help`  
   Confirmed that initialization has no flags and acts on the current directory.

3. **helpful** — `napl init`  
   Initialized `.napl/store` and, crucially, returned a minimal prompt plus an
   ordered first-module workflow and the `.napl` discovery convention.

4. **helpful** — `napl write tiny.napl --ref '{"direction":"prompt","module":"tiny","file":"tiny.napl","lines":"1-8","promptLines":"1-8","note":"Initial tiny Rust module specification"}' <<'EOF' ... EOF`  
   Rejected the intuitive but invalid direction `prompt` without writing. The
   error supplied the exact reference schema, legal directions, types, and an
   example.

5. **helpful** — `napl write tiny.napl <<'EOF' ... EOF`  
   Wrote the valid prompt and clearly reported `applied: true`.

6. **helpful** — `napl check tiny.napl`  
   Reported `valid: true` with an empty findings array.

7. **helpful** — `napl status --module tiny`  
   Revealed the intended first output path (`src/tiny.rs`), owned glob,
   tool-derived `src/lib.rs`, and that the module was pending/untracked.

8. **helpful** — `napl write src/tiny.rs <<'EOF' ... EOF`  
   Created the Rust source, including its missing parent directory.

9. **neutral** — `napl add --help`  
   Listed flags, but described the attribution map only abstractly and gave no
   schema or example.

10. **helpful** — `napl add --module tiny`  
    Staged the first module with an explicit record path.

11. **helpful** — `napl commit`  
    Installed the module, derived `src/lib.rs`, and returned transition,
    receipt, surface, and head identifiers.

12. **helpful** — `napl status --module tiny`  
    Proved the first module was `tracked: true`, `drift: false`,
    `pending: false`, with fresh attribution.

13. **helpful** — `napl edit src/tiny.rs --old-string '    value + 1' --new-string '    value.saturating_add(1)' --ref '{"direction":"code_to_prompt","module":"tiny","file":"src/tiny.rs","lines":[1,3],"promptLines":[1,2],"note":"Use saturating addition while preserving the prompt contract"}'`  
    Atomically edited the file and recorded a reference plus note. It explicitly
    warned that the file remained working-tree drift until commit.

14. **confusing** — `napl status --module tiny`  
    Correctly showed drift, but also showed `staleReferences: 2` immediately
    after the tool itself had accepted and recorded the reference.

15. **helpful** — `napl diff rust`  
    Rendered the exact one-line Rust change as a familiar unified diff.

16. **confusing** — `napl add --module tiny`  
    Refused the edited candidate because the just-recorded code range covered
    the rewritten line, requiring a separate `--attribution` affirmation.

17. **neutral** — `napl write affirmation.json <<'EOF' ... EOF`  
    Created an empty probe file because `add --help` did not expose the map
    contract.

18. **helpful** — `napl add --module tiny --attribution affirmation.json`  
    Rejected the probe and finally returned the complete YAML map contract,
    fields, whole-file token, and example.

19. **neutral** — `napl write affirmation.json <<'EOF' ... EOF`  
    Replaced the probe with YAML-shaped content using inline sequences.

20. **confusing** — `napl add --module tiny --attribution affirmation.json`  
    Said the supplied map “carries no entries” despite visibly supplied entries;
    it did not identify the incompatible syntax or location.

21. **neutral** — `napl write affirmation.yaml <<'EOF' ... EOF`  
    Retried with a YAML extension and inline sequences.

22. **confusing** — `napl add --module tiny --attribution affirmation.yaml`  
    Repeated “carries no entries”; changing the extension did not help.

23. **helpful** — `napl write affirmation.yaml <<'EOF' ... EOF`  
    Rewrote the map to copy the error's block-sequence style exactly.

24. **helpful** — `napl add --module tiny --attribution affirmation.yaml`  
    Accepted the map and staged the edited module.

25. **helpful** — `napl commit`  
    Installed the edited output with fresh attribution.

26. **helpful** — `napl blame src/tiny.rs`  
    Showed that line 2 came from the new transition while lines 1 and 3 came
    from the original transition.

27. **neutral** — `napl log --module tiny`  
    Showed ordered transition history, but not the reference note itself.

28. **helpful** — `napl show fd2f3add8e759537c7a4125f090756084a8bd471952bd3fdb79c4f3d8bb9c2bc`  
    Displayed the committed `code_to_prompt` link, whole-file code endpoint,
    prompt lines 1–2, and the note.

29. **helpful** — `napl edit tiny.napl --old-string 'targets: [rust]' --new-string 'targets: rust'`  
    Refused to create an invalid prompt, identified the parse error, and left
    the file unchanged.

30. **helpful** — `napl check tiny.napl`  
    After direct deliberate corruption, reported `valid: false`, line 5, and
    `expected a flow sequence, found "rust"`.

31. **helpful** — `napl check tiny.napl`  
    After direct healing, reported `valid: true` and no findings.

32. **confusing** — `napl add --module tiny --attribution affirmation.yaml --check`  
    With deliberately malformed Rust, returned `would-stage` and explicitly
    declared target-language validity “not judged.”

33. **harmful** — `napl lint rust`  
    Reported no findings for syntactically invalid Rust, which can mislead a new
    user into believing the generated code is valid.

34. **harmful** — `napl add --module tiny --attribution affirmation.yaml`  
    Staged the syntactically invalid Rust without a diagnostic.

35. **harmful** — `napl commit`  
    Successfully committed the syntactically invalid Rust, despite `add`
    describing an acceptance-verification pass.

36. **confusing** — `napl surface rust --module tiny`  
    Returned an empty surface and no parse diagnostic for the invalid public
    Rust function.

37. **helpful** — `napl add --module tiny --attribution affirmation.yaml`  
    After directly healing the Rust, staged the corrected output.

38. **helpful** — `napl commit`  
    Installed the corrected source with fresh attribution.

39. **helpful** — `napl status --module tiny`  
    Final evidence: `tracked: true`, `drift: false`, `pending: false`,
    `staleReferences: 0`, and attribution `fresh`.

## Results

1. **PASS — first working module.**  
   `tiny.napl` specifies `pub fn add_one(value: i32) -> i32`;
   `src/tiny.rs` implements it; commit derived `src/lib.rs`. Command 12 and the
   final command 39 report the module tracked and clean.

2. **PASS — edited code recorded with a prompt link.**  
   The implementation changed from `value + 1` to
   `value.saturating_add(1)`. Command 15 showed the drift. Command 28 showed the
   committed `code_to_prompt` reference from `src/tiny.rs` to prompt body lines
   1–2 with note “Use saturating addition while preserving the prompt
   contract.” Command 26 attributed changed line 2 to that transition.

3. **FAIL — prompt diagnostics pass; code diagnostics are absent.**  
   Invalid prompt evidence appeared in command 30 and disappeared in command
   31 after healing. Invalid Rust was then deliberately introduced
   (`value.saturating_add(`). Commands 32–36 emitted no language diagnostic;
   worse, `add` and `commit` accepted it. The Rust was healed and the final
   status is clean, but the requested “diagnostic appearing and then going
   away” cannot be demonstrated for code because `napl` never produced one.

## THE RANKED BLOCKER LIST

Ordered by first encounter:

1. **Top-level help is JSON-only.** Missing affordance: a default human-readable
   help view (while retaining JSON behind an explicit flag).
2. **Reference vocabulary is undiscoverable before failure.** Missing
   affordance: legal `--ref` directions and a valid example in `edit --help`
   and `write --help`.
3. **The first workflow requires the user to author generated code before
   tracking it.** Missing affordance: a scaffold/create command that writes the
   prompt and target path template together, or clearer positioning that
   generation is external/manual.
4. **A reference recorded during an edit immediately becomes stale.** Missing
   affordance: have `napl edit --ref` bind the reference to the post-edit range,
   or automatically emit the needed attribution affirmation.
5. **`add --help` does not document the attribution-map format.** Missing
   affordance: schema, valid example, and a command to generate the required
   map from refused transports.
6. **Accepted YAML syntax is narrower than the feedback implies.** Missing
   affordance: accept ordinary inline YAML sequences, or point to the precise
   parse failure instead of saying the map has no entries.
7. **Committing one small edit requires a second hand-authored sidecar.** Missing
   affordance: an interactive or flag-based “affirm this rewritten code
   endpoint” path without manual YAML.
8. **`log` hides the reference note.** Missing affordance: summary fields or a
   direct hint to `show <transition>` for provenance inspection.
9. **No target-language validation runs in `add --check`.** Missing affordance:
   a built-in or configured Rust parse/check gate, with a nonzero exit on
   malformed code.
10. **`lint` reports clean on invalid Rust.** Missing affordance: distinguish
    graph/reachability lint from source-language lint in naming and output.
11. **Normal `add` and `commit` accept malformed Rust.** Missing affordance: make
    the advertised acceptance verification actually run language syntax,
    compiler, or configured gate checks, and refuse commit on failure.
12. **`surface` silently returns no items for invalid public Rust.** Missing
    affordance: report parse failure separately from a genuinely empty public
    surface.

## Verdict

A stranger could probably bootstrap and track a first module today because
`init` is exceptionally instructive and the structured errors often teach the
next step. The experience stops being dependable at the first referenced edit:
the attribution workflow is circular and under-documented, requiring
trial-and-error YAML. Most importantly, the tool can stage and commit
syntactically invalid Rust while `lint` reports no findings. That makes `napl`
usable as a provenance store for a patient expert, but not yet safe or clear
enough for a stranger to trust as a working prompt-to-code workflow.
