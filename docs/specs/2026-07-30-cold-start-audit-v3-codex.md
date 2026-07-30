# `napl` Cold-Start Usability Audit

Scope: black-box use of the `napl` binary only, in an initially empty working directory. I did not search the web or inspect source code or documentation.

## Command log

Ratings describe the command's usefulness to a first-time user, not whether the experiment itself was useful.

1. `pwd && napl --help` — **helpful**  
   Confirmed the workspace and returned a complete JSON command registry with summaries and usage strings.

2. `napl init` — **helpful**  
   Created `.napl/store` and, exceptionally usefully, printed a minimal prompt plus an ordered first-run recipe.

3. `printf '%s\n' '---' 'module: tiny_math' 'deps: []' 'targets: [rust]' '---' 'Provide a public Rust function \`double(value: i32) -> i32\` that returns the input multiplied by two.' | napl write tiny_math.napl` — **helpful**  
   Created the prompt and clearly said it was applied but not yet recorded.

4. `napl check tiny_math.napl` — **helpful**  
   Returned `valid: true` and an empty findings list.

5. `napl status --module tiny_math` — **helpful**  
   Discovered the Rust plan, `ownedGlobs: ["src/**"]`, projection path `src/lib.rs`, and the pending/untracked state.

6. `printf '%s\n' 'pub fn double(value: i32) -> i32 {' '    value * 2' '}' | napl write src/lib.rs` — **neutral**  
   The write succeeded, but the status plan did not make clear that `src/lib.rs` was a derived projection that users must not supply.

7. `napl add --module tiny_math` — **confusing**  
   Said the module “owns nothing” despite `status` reporting `src/**` and `src/lib.rs` existing; it suggested an explicit candidate directory.

8. `napl status` — **neutral**  
   Reported no committed modules and `tiny_math` pending, but did not explain the ownership contradiction.

9. `find . -maxdepth 3 -type f -print` — **helpful**  
   Confirmed that `tiny_math.napl` and `src/lib.rs` really existed.

10. `napl add src --module tiny_math` — **confusing**  
    Following the prior error's candidate-directory advice failed because `lib.rs` was interpreted relative to the candidate root and rejected.

11. `napl add . --module tiny_math` — **confusing**  
    Trying the workspace as the candidate failed on the internal `.napl` path rather than ignoring tool metadata.

12. `printf '%s\n' 'pub fn double(value: i32) -> i32 {' '    value * 2' '}' | napl write candidate/src/lib.rs` — **neutral**  
    Built a clean explicit candidate tree to follow the prior suggestion.

13. `napl add candidate --module tiny_math` — **helpful**  
    Finally revealed the key rule: `src/lib.rs` is a derived projection and cannot be owned.

14. `printf '%s\n' 'pub fn double(value: i32) -> i32 {' '    value * 2' '}' | napl write src/tiny_math.rs` — **helpful**  
    Created a non-projection Rust output under the advertised owned glob.

15. `napl add --module tiny_math` — **helpful**  
    Successfully staged the module and named the staging record.

16. `napl commit` — **helpful**  
    Installed `src/tiny_math.rs`, derived `src/lib.rs`, and returned receipt, head, and transition identifiers.

17. `napl status --module tiny_math` — **helpful**  
    Proved Task 1's desired state: `tracked: true`, `drift: false`, `pending: false`, attribution `fresh`.

18. `napl edit --help` — **helpful**  
    Explained that `--ref` takes one JSON object and listed its conceptual fields.

19. `napl edit src/tiny_math.rs --old-string 'value * 2' --new-string 'value + value' --ref '{"direction":"code_to_prompt","module":"tiny_math","file":"src/tiny_math.rs","lines":[2,2],"promptLines":[6,6],"note":"Equivalent implementation of the prompt requirement: multiply by two."}'` — **helpful**  
    Rejected the physical prompt line number and explained that `promptLines` addresses the normalized body, which had one line; it also printed a complete reference schema and example.

20. `napl edit src/tiny_math.rs --old-string 'value * 2' --new-string 'value + value' --ref '{"direction":"code_to_prompt","module":"tiny_math","file":"src/tiny_math.rs","lines":[2,2],"promptLines":[1,1],"note":"Equivalent implementation of the prompt requirement: multiply by two."}'` — **helpful**  
    Reported `applied: true`, `recorded: true`, fresh attribution, and a transition identifier.

21. `napl blame src/tiny_math.rs` — **confusing**  
    Despite the successful edit, it displayed the old committed text (`value * 2`) and old transition, without the new reference or note.

22. `napl status --module tiny_math && napl diff src/tiny_math.rs` — **confusing**  
    Status showed `drift: true` and two stale references, while diffing the obvious file path said it was untracked and had no baseline.

23. `napl diff tiny_math` — **confusing**  
    Diffing the module name also said it was untracked; help only calls the argument a “target.”

24. `napl diff rust` — **helpful**  
    Revealed the required target spelling and showed the exact `value * 2` to `value + value` drift.

25. `napl show 1c782cd08c32a069cbad4ecda953bab437e27540e95d2fc63eb264d3bc322475` — **neutral**  
    Displayed the edit transition, but did not surface the attached reference or note.

26. `napl show e4074e66cf7ded90962b7a847c72a996b3838d90ccc6f8038d93c2b209888b06` — **neutral**  
    Displayed the receipt, but again did not expose the reference or note.

27. `printf '%s\n' '---' 'module: [broken' 'deps: []' 'targets: [rust]' '---' 'This prompt is intentionally invalid.' | napl write tiny_math.napl` — **helpful**  
    Allowed the intentionally malformed prompt to be placed in the working tree for checking.

28. `napl check tiny_math.napl` — **helpful**  
    Returned `valid: false`, rule `module-name-grammar`, line 2, and a specific explanation and repair suggestion.

29. `printf '%s\n' '---' 'module: tiny_math' 'deps: []' 'targets: [rust]' '---' 'Provide a public Rust function \`double(value: i32) -> i32\` that returns the input multiplied by two.' | napl write tiny_math.napl` — **helpful**  
    Restored the valid prompt.

30. `napl check tiny_math.napl` — **helpful**  
    Confirmed that the prompt diagnostic disappeared: `valid: true`, no findings.

31. `napl add --help` — **helpful**  
    Explained that `--check` runs the whole pipeline without writing.

32. `printf '%s\n' 'pub fn double(value: i32) -> i32 {' '    value +' '}' | napl write src/tiny_math.rs` — **neutral**  
    Wrote intentionally invalid Rust but performed no immediate validation.

33. `napl add --module tiny_math --check` — **confusing**  
    Did not reach Rust validation; reference transport rejected the rewritten referenced line and demanded an attribution file.

34. `printf '%s\n' '{}' | napl write attribution.json && napl add --module tiny_math --check --attribution attribution.json` — **confusing**  
    The empty JSON object was rejected as “not a parseable record,” but no required attribution-file schema or example was supplied.

35. `printf '%s\n' 'pub fn double(value: i32) -> i32 {' '    value * 2' '}' | napl write src/tiny_math.rs` — **helpful**  
    Restored the referenced code region to isolate code validation from reference transport.

36. `printf '%s\n' 'pub fn broken( {' | napl write src/broken.rs` — **neutral**  
    Added a separate malformed owned Rust file.

37. `napl add --module tiny_math --check` — **harmful**  
    Reported `checked: true` and `would-stage` despite the malformed Rust file, creating a false impression that code validity had been checked.

38. `printf '%s\n' 'pub fn double(value: i32) -> i32 { let =' '    value * 2' '}' | napl write src/tiny_math.rs` — **neutral**  
    Put a syntax error into the compiled module while preserving the referenced second line.

39. `napl add --module tiny_math --check` — **harmful**  
    Again reported `checked: true` and `would-stage`; it did not diagnose plainly invalid Rust in the module's primary source file.

40. `napl lint --help && napl lint rust` — **helpful**  
    Clarified that lint checks reachability/surface/staleness, not Rust syntax, and refused honestly because no `roots` declaration existed.

41. `napl diff rust` — **helpful**  
    This was the only `napl` report that visibly exposed the invalid code, showing the malformed line in a tracked patch.

42. `printf '%s\n' 'pub fn double(value: i32) -> i32 {' '    value * 2' '}' | napl write src/tiny_math.rs` — **helpful**  
    Restored valid Rust.

43. `rm src/broken.rs attribution.json candidate/src/lib.rs` — **neutral**  
    Removed only the deliberately created experimental files; these were untracked audit artifacts.

44. `napl check tiny_math.napl && napl diff rust && napl status --module tiny_math` — **helpful**  
    Final proof: prompt valid with no findings, Rust patch empty, and module tracked with no drift, pending work, or stale references.

## Task results

1. **PASS — first working module.**  
   Evidence: command 16 installed `src/tiny_math.rs` and derived `src/lib.rs`; command 17 reported `tracked: true`, `drift: false`, `pending: false`, attribution `fresh`. Command 44 reconfirmed the same clean state.

2. **PASS — edited code with a prompt reference/note.**  
   Evidence: command 20 accepted a `code_to_prompt` reference from `src/tiny_math.rs` line 2 to normalized prompt body line 1, including the note “Equivalent implementation of the prompt requirement: multiply by two,” and reported `recorded: true`. Command 24 showed the resulting tracked drift from `value * 2` to `value + value`. The edit was later restored to complete Task 3's heal and leave the workspace clean.

3. **PASS, with a serious validation caveat — broke and healed prompt and code.**  
   Evidence: command 28 produced a precise invalid-prompt diagnostic, and command 30 made it disappear. Commands 38–41 put invalid Rust in the primary source and exposed it as a tracked `napl diff`; command 44 showed the patch disappear after healing. However, commands 37 and 39 show that `napl add --check` does **not** validate Rust syntax even though it reports `checked: true`.

## THE RANKED BLOCKER LIST

Ordered by when a new user encounters each obstacle:

1. **The status plan presents `src/lib.rs` without labeling it as forbidden user input.** Missing affordance: mark projections explicitly as tool-generated and print the first legal owned output example, such as `src/<module>.rs`.

2. **`add --module` says the module owns nothing even when the advertised projection exists under `src/**`.** Missing affordance: explain that projection-only trees do not count as owned output and name the legal next file to create.

3. **The suggested “explicit candidate directory” recovery path is underspecified.** Missing affordance: show the candidate-root layout and automatically ignore `.napl` when `.` is supplied.

4. **Reference line coordinates are normalized-body lines, not file lines.** Missing affordance: put that distinction and a complete JSON example directly in `edit --help`, before the user has to fail once.

5. **A successful, “recorded” edit still appears as drift, while `blame` shows the old text.** Missing affordance: state clearly whether `edit` records provenance without advancing the committed baseline, and add a view that displays working-tree blame/reference state.

6. **The accepted reference and note are not discoverable through `blame`, `show <transition>`, or `show <receipt>`.** Missing affordance: print the reference object in the edit result and expose a documented command for querying references/notes.

7. **`diff <target>` does not say that “target” means `rust`, not a module or file.** Missing affordance: call the operand `<target-name>`, list valid target names, and provide examples in command help.

8. **Reference transport can block code checking with an attribution-file demand whose schema is absent.** Missing affordance: print a copyable attribution JSON template and provide `napl add --help` documentation for its record shape.

9. **`add --check` reports `checked: true` for syntactically invalid Rust.** Missing affordance: either run the target compiler/parser, report validation as unavailable/skipped, or rename the field so it cannot be mistaken for code validation.

10. **`lint` requires `roots`, but the minimal prompt generated by `init` omits it.** Missing affordance: include `roots` in the starter prompt or provide an init option that creates a lint-ready workspace.

## Verdict

A patient stranger could create and commit a first module today because `napl init` provides a strong, copyable recipe and the JSON diagnostics are often unusually specific. The happy path breaks at the crucial distinction between derived projections and owned outputs, though, and later semantics are much harder to trust: a “recorded” edit remains drift, its note is difficult to retrieve, and `add --check` says `checked: true` while accepting invalid Rust. The tool is usable for an exploratory technical user who reads every JSON field and is willing to probe errors, but it is not yet safe or self-explanatory enough for a typical stranger to use confidently without external guidance.
