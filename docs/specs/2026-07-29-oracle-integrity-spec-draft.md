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

Every edit whose diff touches an owned code file must name a witness test W
with three verified properties, each established by execution, never by
inspection. An edit touching only prose is exempt, explicitly and only that.
There is no opt-out by claiming a lower grade; a behavior change without a
witness does not land.

- W fails against the pre-edit artifact.
- W passes against the post-edit artifact.
- W passes in the with-S arm of the ablation run at its recorded n and k; this
  leg shares the ablation's samples rather than adding a single-sample check,
  because single-sample regeneration noise was measured at 20 percent in S11.
  A code edit whose entries claim only the referential grade gets no ablation
  run under the on-demand cadence; its witness is recorded artifact-verified
  only, a named state the first two legs still establish by execution, and the
  third leg attaches if and when the entry is ever checked.

Fails-before means the assertion itself: W loaded a successfully built pre-edit
artifact and its assertion evaluated false, or its asserted throw did not occur.
A pre-edit run that fails to load, fails to compile, or errors outside the
assertion is not a differential failure and is refused as
witness-not-differential; otherwise an unrelated missing export would certify
any edit that adds it.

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

::: test
name: a witness that errors pre-edit outside its assertion is not differential
given: { workspace: fixture_two_modules, edit: adds_missing_export, witness: fails_before_on_load_error }
expect: { outcome: witness_not_differential, staged: false }
:::

## Rule 2: the frozen oracle

When any validation runs for an edit (the differential witness legs, the
on-demand ablation batch, the commit re-run), the test set it runs against is
the store-recorded set as of the start of that validation, identified by its
test-set hash. All legs of one claim share one snapshot; if the recorded set
moved between an early leg and commit, the cheap legs re-run under the moved
hash rather than a verdict mixing two oracles. Tests the working tree added or
modified since that snapshot do not participate in judging the edit, with
exactly one exception: the edit's own new witness, which participates flagged
as new oracle content and requires confirmation under rule 3.

The exception is bounded by content: a verdict binds its witness by content
hash, one confirmation confirms exactly one content hash, and that confirmation
covers however many claims name that hash. A verdict that included a flagged
unconfirmed witness is itself pending: it cannot install, and commit refuses
while the confirmation is open. Such a verdict records the frozen test-set hash
plus the flagged witness's content hash as a distinct field; if confirmation
lands a witness whose content differs from the recorded hash, the verdict is
discarded, not demoted, and the check re-runs against the confirmed content.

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

::: test
name: commit refuses while the edit's witness confirmation is pending
given: { workspace: fixture_two_modules, edit: behavior_change_with_new_witness, confirmation: open }
expect: { commit_outcome: refused, verdict_installed: false }
:::

## Rule 3: oracle changes are their own flagged transitions

Adding, modifying, or deleting a `::: test` case is its own verb invocation,
surfaced in status as an oracle change awaiting confirmation, and confirmed by a
human before it becomes part of the judging set. A confirmed oracle change
never deletes history: verdicts recorded against the prior test-set hash
simply read as prior-oracle currency from then on, per rule 4's computed
currency, with no stored transition, never silently re-judged and never
presented as current.

What this does not guarantee, stated plainly: a human who confirms a weakened
test set has still weakened it. The guarantee is narrower: weakening cannot
happen inside the loop without surfacing as an explicit, separately confirmed
oracle change, and history never pretends the old verdicts were judged by the
new oracle.

::: test
name: a confirmed test change reads prior verdicts as prior-oracle currency
given: { workspace: fixture_two_modules, history: [supported_entry], event: oracle_change_confirmed }
expect: { currency: prior_oracle, rejudged: false, deleted: false, stored_transition: false }
:::

## Rule 4: verdict provenance

Grades and verdict records are compiler-owned state, written only by the
validation runner into store-side records keyed by the run. They never arrive
from outside: a candidate attribution map that carries a grade, a verdict, or
any rule-4 field is invalid-candidate, because a verdict the compiler did not
compute is a verdict the compiler refuses to believe, the same law the receipt
already lives by. This bans verdict fields in attribution maps only; the
existing `napl add --usage` evidence path for generation usage is untouched,
the validation run's own usage being the compiler-owned field meant here. `napl add --no-verify` caps every entry it stages at the
referential grade and stale, stated here so the escape hatch cannot smuggle a
higher grade past the validation path it skips.

A verdict is never a bare boolean. Every recorded verdict carries:

- the generator model identity,
- the prompt slice hash it regenerated from,
- the test-set hash it was judged against,
- the sample count n and threshold k actually used,
- the geometry metric identifier,
- the per-arm raw counts, so a margin of one is distinguishable from unanimity,
- the usage envelope of the sampling run when available, unavailable never zero,
  so `napl cost` prices validation the same way it prices generation.

Grade and currency are orthogonal axes, and currency is computed, never stored.
The grade is referential or ablation-supported, a fact about what check ran.
Currency is current, prior-oracle, or prior-model, derived at read time by
comparing the verdict's recorded model identity and test-set hash against the
present ones. Nothing ambient has to fire a transition when a model upgrades or
an oracle change confirms: the next read compares and reports. A non-current
verdict is served as its grade under its recorded conditions, never presented
as current, never silently re-judged; re-verification under a new model or new
oracle is an explicit human act informed by the Phase 7 canary. This is the
WS-D observability guarantee, and both this draft and the attribution-claim
draft use this vocabulary; any earlier wording there that read as demotion to
referential on a model change is superseded by currency.

A rejected verdict is not a quiet downgrade. When a commit would install an
entry whose latest verdict is rejected (freeloader, wrong span, wrong
sentence), that is a pending flag requiring explicit human dismissal, distinct
from under-determined's warning; dismissal installs the entry at referential
with the rejection retained in history. Without this, refuted causal claims
would land silently as ordinary attributions and hover would present them
anyway.

::: test
name: a verdict record carries model, slice hash, test-set hash, n, k, and raw counts
given: { workspace: fixture_two_modules, entry: true_claim_with_witness, ablation: run }
expect: { verdict_records: [model, prompt_slice_hash, test_set_hash, n, k, geometry_metric, raw_counts] }
:::

::: test
name: a candidate attribution claiming a grade or verdict is rejected
given: { workspace: fixture_two_modules, candidate: attribution_carries_ablation_supported }
expect: { outcome: invalid_candidate, grade_recorded: false }
:::

::: test
name: a no-verify stage never records a grade above referential
given: { workspace: fixture_two_modules, add: no_verify }
expect: { grade: referential, attribution_status: stale }
:::

::: test
name: a commit installing an entry with a rejected verdict requires human dismissal
given: { workspace: fixture_two_modules, entry: latest_verdict_rejected, dismissal: absent }
expect: { commit_outcome: refused, pending_flag: rejected_verdict }
:::

::: test
name: a model change reads as prior-model currency without any stored transition
given: { workspace: fixture_two_modules, history: [supported_entry], event: model_identity_changed }
expect: { grade: ablation_supported, currency: prior_model, stored_transition: false }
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

The claim, revised after the 2026-07-29 adversarial review reopened and closed
this phase: given rules 1 through 4, an edit cannot validate itself. The
judging set is frozen before the edit's influence (rule 2), so the edit cannot
select or weaken its judges. The only test the edit may contribute is its own
witness, bound by content hash, and no verdict that leaned on it installs
before an explicit human yes on exactly that content (rules 2, 3). The witness
must fail pre-edit by assertion on a loaded artifact (rule 1), so tautologies
and unrelated load failures cannot serve. Verdicts are compiler-computed only;
a candidate cannot carry one in, and no-verify caps at referential (rule 4).
Rejected verdicts flag rather than land quietly, and currency is derived at
read time, so demoted history cannot be consumed as current (rule 4). Residual
honest hole, unchanged: a human can confirm a bad oracle change or dismiss a
rejection; the design surfaces those decisions, it does not prevent them.

Amendment note for the eventual splice: the new refusals
(witness-not-differential, witness-missing, oracle-conflict, pending-flag
refusals) must join napl.napl's closed terminal-outcome table with pinned exit
codes, riding a CONTRACT_VERSION bump, and must not reuse mapping-integrity,
which names surface-extraction violations today.

## Relation to the plan

Discharges the Phase 2 deliverables. Requirement 5 lands as coverage honesty,
requirement 8 as rule 1, requirement 10 as rules 2 and 3, WS-D and WS-O
obligations as rules 3 and 4. Exit gate: an adversarial read-only review of this
draft together with the attribution-claim draft, hunting any path by which an
edit validates itself other than a surfaced and confirmed oracle change; any
found bypass reopens the phase. The `::: test` cases above are drafted for the
eventual `napl.napl` amendment and follow its directive grammar.
