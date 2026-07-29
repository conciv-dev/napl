# Draft: oracle integrity

Date: 2026-07-29
Status: Phase 2 deliverable of `2026-07-29-napl-edit-write-plan.md`. Companion to
`2026-07-29-attribution-claim-spec-draft.md`, whose parameters were decided after
spike S11 (n 5, strict majority 3 of 5, region-scoped geometry, four verdict
states, on-demand cadence, under-determined warns). This draft specifies the
rules that make the test-pass verdict itself trustworthy. Discharges
requirements 5, 8, 10 and the Phase 2 obligations of workstreams WS-D and WS-O.
Authored, not yet generated from; the exit gate is an adversarial read-only
review finding no self-certification path.

## Why this layer exists

Every verdict in the attribution design is "the regeneration passes the tests".
That verdict is only as good as the oracle's independence: if an edit can add,
weaken, select, or inject the `::: test` cases that judge it, the round-trip is
self-certifying and proves nothing. The four rules below close the loop the only
way it can be closed, by construction rather than by review.

---

## Rule 1: the differential witness

Every edit that claims more than the referential grade must name a witness test
W with three verified properties, each established by execution, never by
inspection:

- W fails against the pre-edit artifact.
- W passes against the post-edit artifact.
- W passes against an isolated regeneration from the updated prompt.

A witness that already passed before the edit proves nothing about the edit and
is refused. An edit with no failing-before witness is refused with a directive
naming the fix: add the test first, as its own flagged oracle change, then make
the edit. The refusal is a hard error at edit time, not a status note.

The pre-edit run is the same layer 0 precondition the attribution spec records
as witness-on-artifact; S11 showed it alone rejects a confidently-wrong claim
before any generation is spent.

::: test
name: an edit whose witness already passes pre-edit is refused
given: { workspace: fixture_two_modules, edit: behavior_change, witness: passes_before }
expect: { outcome: witness_not_differential, staged: false }
:::

::: test
name: an edit with no witness is refused with an add-the-test-first directive
given: { workspace: fixture_two_modules, edit: behavior_change, witness: absent }
expect: { outcome: witness_missing, fix_directive: add_test_as_oracle_change }
:::

## Rule 2: the frozen oracle

When any validation runs for an edit (the differential witness legs, the
on-demand ablation batch, the commit re-run), the test set it runs against is
the store-recorded set as of the start of that validation, identified by its
test-set hash. Tests the working tree added or modified since that snapshot do
not participate in judging the edit, with exactly one exception: the edit's own
new witness, which participates flagged as new oracle content and requires
confirmation under rule 3.

An edit call that would modify a `::: test` block in the same call that modifies
code the block exercises is refused outright. Changing a test is a distinct act.

::: test
name: an edit modifying a test it is judged by in the same call is refused
given: { workspace: fixture_two_modules, edit: touches_code_and_its_test }
expect: { outcome: oracle_conflict, staged: false }
:::

::: test
name: validation judges against the snapshot test set, not working-tree edits
given: { workspace: fixture_two_modules, edit: behavior_change, working_tree: test_weakened_after_snapshot }
expect: { judged_against: snapshot_test_set_hash, weakened_test_participated: false }
:::

## Rule 3: oracle changes are their own flagged transitions

Adding, modifying, or deleting a `::: test` case is its own verb invocation,
surfaced in status as an oracle change awaiting confirmation, and confirmed by a
human before it becomes part of the judging set. A confirmed oracle change
demotes, never deletes: every verdict recorded against the prior test-set hash
drops to a verified-under-prior-oracle state, visible as such, never silently
re-judged and never presented as current.

What this does not guarantee, stated plainly: a human who confirms a weakened
test set has still weakened it. The guarantee is narrower: weakening cannot
happen inside the loop without surfacing as an explicit, separately confirmed
oracle change, and history never pretends the old verdicts were judged by the
new oracle.

::: test
name: a confirmed test change demotes prior verdicts to verified-under-prior-oracle
given: { workspace: fixture_two_modules, history: [supported_entry], event: oracle_change_confirmed }
expect: { prior_verdicts: verified_under_prior_oracle, rejudged: false, deleted: false }
:::

## Rule 4: verdict provenance

A verdict is never a bare boolean. Every recorded verdict carries:

- the generator model identity,
- the prompt slice hash it regenerated from,
- the test-set hash it was judged against,
- the sample count n and threshold k actually used,
- the geometry metric identifier,
- the per-arm raw counts, so a margin of one is distinguishable from unanimity,
- the usage envelope of the sampling run when available, unavailable never zero,
  so `napl cost` prices validation the same way it prices generation.

This record is what makes model drift observable (WS-D): a model change demotes
every verdict whose recorded identity differs from the current generator to
verified-under-prior-model, a state that is neither fresh nor stale and is never
silently re-judged. Re-verification under a new model is an explicit human act
informed by the Phase 7 canary.

::: test
name: a verdict record carries model, slice hash, test-set hash, n, k, and raw counts
given: { workspace: fixture_two_modules, entry: true_claim_with_witness, ablation: run }
expect: { verdict_records: [model, prompt_slice_hash, test_set_hash, n, k, geometry_metric, raw_counts] }
:::

## Coverage honesty

The verdict layer records, per entry, which behaviors are witness-pinned. Status
surfaces attributed-but-unwitnessed spans as their own state, never folded into
green. This is the intended free-where-untested property made visible: an
unwitnessed behavior is unprotected by design, and the vocabulary says so
instead of implying otherwise.

::: test
name: an attributed span with no witness reports as attributed-unwitnessed, not green
given: { workspace: fixture_two_modules, entry: referential_only_with_span }
expect: { status_state: attributed_unwitnessed, folded_into_green: false }
:::

## The self-certification argument

The claim the exit review must attack: given rules 1 through 4, an edit cannot
validate itself. Sketch of why. The judging set is frozen before the edit's
influence (rule 2), so the edit cannot select or weaken its judges. The only
test the edit may contribute is its own witness, which is flagged and separately
confirmed (rules 2, 3), so injection requires an explicit human yes on exactly
the injected content. The witness must fail pre-edit by execution (rule 1), so a
tautological always-pass test cannot serve. And the verdict record (rule 4)
pins what judged what, so a later weakening cannot rewrite what an old verdict
meant. Residual honest hole: a human can confirm a bad oracle change; the
design surfaces that decision, it does not prevent it.

## Relation to the plan

Discharges the Phase 2 deliverables. Requirement 5 lands as coverage honesty,
requirement 8 as rule 1, requirement 10 as rules 2 and 3, WS-D and WS-O
obligations as rules 3 and 4. Exit gate: an adversarial read-only review of this
draft together with the attribution-claim draft, hunting any path by which an
edit validates itself other than a surfaced and confirmed oracle change; any
found bypass reopens the phase. The `::: test` cases above are drafted for the
eventual `napl.napl` amendment and follow its directive grammar.
