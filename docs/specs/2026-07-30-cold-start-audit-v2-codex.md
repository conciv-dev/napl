# `napl` Cold-Start Usability Audit

Audit constraints: I began with no product knowledge, used only the `napl`
executable as a teacher, did not search the web, and did not read source code or
documentation. Prompt and Rust files were written directly in the current
directory. Ratings describe the command's usefulness to a first-time user.

## Command log

1. **helpful** — `napl --help`
   Returned a machine-readable command registry with summaries and usage.
2. **helpful** — `napl init`
   Initialized `.napl/store` and, unusually helpfully, returned a minimal prompt
   plus a five-step getting-started sequence.
3. **helpful** — `napl check tiny.napl`
   Confirmed the newly written prompt was valid with `findings: []`.
4. **helpful** — `napl status --module tiny`
   Revealed the Rust plan: `ownedGlobs: ["src/**"]` and projected
   `src/lib.rs`, but did not report tracking/cleanliness.
5. **neutral** — `napl add --help`
   Listed flags, but did not explain candidate layout or the attribution schema.
6. **confusing** — `napl add tiny.napl`
   Rejected the prompt because no module owns it, despite `init` saying prompt
   discovery needs no registration; the distinction between discovered input
   and staged output is not explained.
7. **confusing** — `napl add --module tiny`
   Said the module owned nothing although `src/lib.rs` existed under the
   `src/**` glob shown by status.
8. **confusing** — `napl add candidate --module tiny`
   Rejected `candidate/src/lib.rs` as a derived projection, even though status
   specifically names `src/lib.rs`.
9. **confusing** — `napl add candidate2 --module tiny`
   Rejected `candidate2/lib.rs` as not allowed for crate `""`; it did not show
   an allowed example or explain the empty crate name.
10. **helpful** — `napl add candidate3 --module tiny`
    Established that `candidate3/src/tiny.rs` had the correct layout, then
    precisely identified the missing attribution update.
11. **helpful** — `napl add candidate3 --module tiny --no-verify`
    Successfully staged the candidate and returned the exact staging-record
    path needed by the next command.
12. **helpful** — `napl commit --staged .napl/staging/tiny-d46460afb3301ff3`
    Installed `src/tiny.rs`, generated `src/lib.rs`, and returned durable
    receipt, head, and transition identifiers.
13. **confusing** — `napl status --module tiny`
    Repeated only the module plan; it did not say whether the module was tracked
    or clean.
14. **helpful** — `napl status`
    Showed the committed module with `drift: false` and `pending: false`.
    It also exposed `attribution.status: "absent"`, a consequence of the only
    discoverable successful staging route.
15. **confusing** — `napl edit src/tiny.rs --old-string 'value * 2' --new-string 'value + value' --ref tiny.napl`
    Rejected the natural reference spelling because `--ref` secretly requires
    JSON.
16. **confusing** — `napl edit --help`
    Described `--ref` only as “a reference”; it supplied no JSON schema or
    example.
17. **confusing** — `napl edit src/tiny.rs --old-string 'value * 2' --new-string 'value + value' --ref '"tiny.napl"'`
    Revealed that the JSON must be an object, but not its fields.
18. **confusing** — `napl edit src/tiny.rs --old-string 'value * 2' --new-string 'value + value' --ref '{"path":"tiny.napl"}'`
    Revealed a required “direction” one validation error at a time.
19. **confusing** — `napl edit src/tiny.rs --old-string 'value * 2' --new-string 'value + value' --ref '{"direction":"prompt","path":"tiny.napl"}'`
    Said `prompt` is not a valid direction without listing valid directions.
20. **confusing** — `napl edit src/tiny.rs --old-string 'value * 2' --new-string 'value + value' --ref '{"direction":"source","path":"tiny.napl"}'`
    Said `source` is not valid and again omitted the allowed values.
21. **neutral** — `napl edit src/tiny.rs --old-string 'value * 2' --new-string 'value + value'`
    Applied the edit, but reported `recorded: false`; the command named “capture
    the change as a record” silently needs undisclosed extra provenance.
22. **helpful** — `napl status`
    Clearly showed `drift: true` after the edit.
23. **helpful** — `napl add --module tiny --no-verify`
    Staged the edited owned tree and returned its new staging-record path.
24. **helpful** — `napl commit --staged .napl/staging/tiny-3d625f9142d4cacd`
    Recorded the implementation edit as transition
    `9cb368f1917c89ee0c0cd8a91199b9cec48c3cb61abefe5ed0b6b4978ca8159c`.
25. **helpful** — `napl notes add --to 9cb368f1917c89ee0c0cd8a91199b9cec48c3cb61abefe5ed0b6b4978ca8159c --note 'Implementation edit preserves the behavior specified in tiny.napl.'`
    Attached a note explicitly linking the edit transition to `tiny.napl`.
26. **neutral** — `napl log --module tiny`
    Showed both transitions, but not the note attached to the second one.
27. **neutral** — `napl show 9cb368f1917c89ee0c0cd8a91199b9cec48c3cb61abefe5ed0b6b4978ca8159c`
    Showed the transition record, but still did not surface attached notes.
28. **confusing** — `napl show c0176923fc1482ada36cb1e7f98ed2d06144e57acaa142fb6031df2fd6dfdf26`
    Identified the returned note hash only as a 158-byte blob.
29. **helpful** — `napl cat-file c0176923fc1482ada36cb1e7f98ed2d06144e57acaa142fb6031df2fd6dfdf26`
    Finally displayed both the note text naming `tiny.napl` and its transition.
30. **harmful** — `napl check tiny.napl`
    With `module: [` in frontmatter, reported `valid: true`; this malformed-
    looking value passes and gives no warning about the unusable module name.
31. **helpful** — `napl check tiny.napl`
    After changing the field to empty `module:`, reported `valid: false` and
    `empty scalar`, though it reported line 1 rather than the physical line 2.
32. **helpful** — `napl check tiny.napl`
    After restoring `module: tiny`, returned `valid: true` and no findings.
33. **confusing** — `napl add --module tiny`
    With a closing Rust brace deliberately removed, stopped at missing
    attribution instead of checking or reporting invalid Rust.
34. **confusing** — `napl lint tiny`
    Interpreted `tiny` as a target rather than a module and listed known targets.
35. **confusing** — `napl lint rust`
    Refused all linting because no `roots` declaration existed; neither `init`
    nor the minimal prompt mentioned `roots`.
36. **confusing** — `napl add --module tiny --attribution attribution.json`
    With `{}` as a probe, said the record was not parseable but gave no required
    schema or example.
37. **neutral** — `napl blame src/tiny.rs`
    Confirmed the file was tracked and attributed committed lines to
    transitions, but showed the committed closing brace rather than warning
    that it was missing from the working tree.
38. **confusing** — `napl diff src/tiny.rs`
    Treated a file path as a target and claimed it was untracked; help does not
    define the meaning of `<target>`.
39. **helpful** — `napl diff rust`
    Displayed the exact tracked patch with the missing closing brace, providing
    the only `napl` diagnostic of the deliberately invalid code.
40. **helpful** — `napl diff rust`
    After restoring the brace, returned an empty patch and `tracked: true`,
    showing that the code drift diagnostic had gone away.
41. **helpful** — `napl status`
    Final evidence: module `tiny` has `drift: false`, `pending: false`,
    `staleReferences: 0`, and a committed `outputTree`.

## Results

1. **PASS — first tracked, clean module.** `tiny.napl` specifies the tiny Rust
   `double(i32) -> i32` function. The hand-written implementation is installed
   as `src/tiny.rs`, with generated projection `src/lib.rs`. Commit command 12
   returned `outcome: "success"`; command 14 showed `drift: false` and
   `pending: false`. This required `--no-verify`, so the final state remains
   explicitly `attribution.status: "absent"`.
2. **PASS — implementation edit recorded and linked.** The implementation was
   changed from multiplication to addition, staged, and committed as transition
   `9cb368...8159c`. Command 25 attached a note linking that transition to
   `tiny.napl`; command 29 displayed both together. Command 22 also showed the
   intermediate drift.
3. **PASS WITH LIMITATION — failures appeared and were healed.** The invalid
   prompt produced `valid: false` plus `empty scalar`; after repair it produced
   `valid: true` and no findings. Removing the Rust closing brace produced a
   tracked patch in `napl diff rust`; restoring it produced an empty patch.
   However, `napl` never diagnosed the Rust syntax error as syntax—it only
   exposed textual drift. Verified staging was blocked by the undocumented
   attribution format.

## THE RANKED BLOCKER LIST

Ordered by when a new user encounters each obstacle:

1. **Top-level help is JSON-only.** Missing affordance: a human-readable default
   help view, examples, and a “first module” path (while preserving JSON behind
   an explicit flag).
2. **Inputs and owned outputs are not distinguished.** Missing affordance:
   explain that discovered `.napl` files are inputs and cannot be staged via
   `napl add <prompt>`.
3. **Candidate directory shape is unspecified.** Missing affordance: status/add
   help should print an accepted candidate tree such as `src/<module>.rs` and
   clearly label `src/lib.rs` as tool-generated and forbidden in candidates.
4. **`status --module` does not show status.** Missing affordance: include
   tracked, drift, pending, and attribution state, or rename this mode to
   `plan`.
5. **Attribution is mandatory for verification but undocumented.** Missing
   affordance: a versioned JSON schema, a minimal example, a generator command,
   and validation errors that identify missing fields.
6. **The happy path requires `--no-verify`.** Missing affordance: either create
   a valid default attribution during `init`/first add or guide the user through
   creating one without disabling verification.
7. **`edit --ref` has a hidden JSON contract.** Missing affordance: show an
   example object and enumerate valid `direction` values in help and errors.
8. **`edit` can apply without recording.** Missing affordance: explain before
   mutation what provenance is needed, or make the default behavior match the
   “capture the change as a record” summary.
9. **Attached notes are not discoverable from log/show.** Missing affordance:
   list note hashes and text (or a notes subcommand) when displaying a
   transition.
10. **Prompt validation accepts suspicious module names and mislocates errors.**
    Missing affordance: validate module-name syntax and report physical,
    one-based frontmatter line numbers.
11. **`lint` requires undeclared roots absent from onboarding.** Missing
    affordance: include `roots` in the minimal prompt or explain how/when to
    declare them in `lint --help`.
12. **Targets, modules, and paths are easy to confuse.** Missing affordance:
    name arguments explicitly (`--target`, `--module`, `--path`) and have errors
    suggest the corrected command, especially for `diff` and `lint`.
13. **Invalid generated code receives no syntax diagnostic.** Missing
    affordance: a direct `napl check-code`/`napl verify` command, or run target
    validation before provenance validation and report compiler diagnostics.

## Verdict

A stranger can create and track a module today only if they are comfortable
reverse-engineering JSON errors and disabling verification. `init` is the best
part: it gives a concrete schema and sequence, and the object/transition model
is internally coherent once a commit succeeds. But the sequence breaks at the
candidate layout and attribution steps, the edit-reference contract cannot be
learned from help, and invalid Rust is reported only as textual drift rather
than a code diagnostic. The tool is usable by a determined expert performing
trial-and-error, not yet by an ordinary cold-start user following its own
affordances.
