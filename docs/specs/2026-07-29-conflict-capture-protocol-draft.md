# Draft: conflict and capture protocol

Date: 2026-07-29
Status: ACCEPTED by the user on 2026-07-29, including the two admitted
incompletenesses (undetected contradictions on untested behavior, misclassified
idempotence) and the conservative defaults holding until S12 and S13 report.
The Phase 3 gate is closed. Companion to
the attribution-claim and oracle-integrity drafts, both revised after the
adversarial review that closed Phase 2. This draft fixes the protocol for every
case where the spike program showed the model layer unreliable or silently
opinionated. Discharges requirements 1, 2, 3, 4, 6, 11, 12.

Evidence status: spikes S12 (contradiction-screen sizing) and S13 (conditional
survival) both ran to roughly seventy percent before a session limit ended
them; S12 had additionally surfaced a systematic label-reason mismatch in judge
outputs. Their measured rates are pending. Every parameter below that depends
on them is marked PENDING-S12 or PENDING-S13 and carries a conservative
default usable until the numbers land. The phase gate is the user accepting
this protocol including its two admitted incompletenesses; the pending numbers
refine parameters, they do not change the protocol's shape.

## Contradiction detection (requirements 1, 11)

S7 and E1: agents detect contradictions and silently resolve them
non-deterministically, by semantic prior or recency, hedging but committing.
Codex 2 and Fable 2: the detection itself is a flaky LLM judgment, so
requirement 1 cannot lean on a semantic oracle. The protocol is two layers,
conservative, admittedly incomplete.

Layer A, deterministic, runs on tests and recorded verdicts, never on prose:

- A new edit's witness fails under the behavior the committed prompt's recorded
  verdicts pin for the same input surface.
- Two sentences claim the same witness input with different expected outputs.

Within its definition Layer A never misses, and its verdicts are reproducible
byte-for-byte.

Layer B, advisory LLM screen: k independent blind samples are asked only
whether two sentences conflict, any flag blocks. Each sample sees the two
sentences and the module's one-line purpose, never the hypothesis or another
sample's answer. k is PENDING-S12; the conservative default is 3. S12's
partial finding that judges' yes-no labels sometimes contradict their own
written reasons means the label alone is the signal and the reason is recorded
for the human, never parsed for the verdict.

Refusal semantics: anything flagged by either layer is a hard error. The edit
does not land, nothing merges, the message names both sentences and asks the
human to disambiguate. Order, generality, and recency never arbitrate. A
dismissal is recorded so the same pair does not re-flag on every subsequent
edit.

Admitted incompleteness, in the spec text itself: a contradiction neither
layer catches, on a behavior no test exercises, ships silently, exactly as it
would today. The guarantee is no silent resolution of detected conflicts,
never detection itself.

::: test
name: a layer-a witness disagreement is a hard error naming both sentences
given: { workspace: fixture_two_modules, edit: witness_contradicts_recorded_behavior }
expect: { outcome: contradiction, staged: false, names_both_sentences: true }
:::

::: test
name: a layer-b flag blocks and a recorded dismissal stops re-flagging
given: { workspace: fixture_two_modules, edit: flagged_pair_previously_dismissed }
expect: { staged: true, reflagged: false }
:::

## Reconciliation surfacing (requirement 2)

S9: mergers reconcile contradictory prose by silently favoring specificity.
The rewrite may be right; the silence is not. Every synthesis that rewrites
existing prompt sentences is presented as a before and after diff of the
affected lines and blocks staging until the author confirms. Specificity-wins
is a proposal, never a decision. Confirmation is cheap by construction: both
versions shown, one question asked.

::: test
name: a merge rewriting existing prose blocks until the author confirms the diff
given: { workspace: fixture_two_modules, edit: sentence_requiring_reconciling_merge, confirmation: absent }
expect: { staged: false, diff_presented: true }
:::

## Removal context (requirement 3)

F1: removal regenerations honor absence 3/3, but 0/3 diff-only describers
framed a removal as one; all appended a negation. A removal edit therefore
feeds the describer the current spec prose of the owning section, through the
working-tree read mode Phase 5 builds, so it deletes the responsible sentence.
A removal landing as an added do-not sentence is detected lexically as a
heuristic and flagged for confirmation; the heuristic is advisory and its
misses are bounded by the round-trip, since a deleted behavior with a
surviving sentence fails regeneration.

::: test
name: a removal deletes the responsible sentence instead of appending a negation
given: { workspace: fixture_two_modules, edit: behavior_removal, describer_context: current_section_prose }
expect: { sentence_deleted: true, negation_appended: false }
:::

## Universality-constrained capture (requirements 4, 12)

F4B: demanding universal rules with no example values raised capture from 3/5
to 5/5. Fable 6: that instruction flattens genuinely conditional behavior into
false universals. The corrected instruction, verbatim core:

State the rule at its true generality. Use no example values. Do not invent
conditions the change does not have. If the change is genuinely conditional,
state the condition exactly; do not generalize it away.

A condition explicitly present in the author's message, or exercised by a
distinguishing witness on both sides of the gate, is preserved verbatim, never
flattened. Flattening and over-narrowing rates for this instruction are
PENDING-S13; until measured, every conditional edit's capture is verified by
the mechanical probe S13 defined, regenerating from the captured sentence
alone and executing inputs inside and outside the condition, with a probe
failure surfacing to the author.

::: test
name: a genuinely conditional edit's condition survives capture
given: { workspace: fixture_two_modules, edit: conditional_behavior_change, capture: constrained_describer }
expect: { condition_preserved: true, probe_inside_gate: pass, probe_outside_gate: pass }
:::

## Single-source placement (requirement 6)

E2, S10: duplicated cross-section prose is safe only for idempotent rules, and
mergers avoided doubling only by reflexively hoisting. A rule relevant to more
than one section is placed once and referenced. Non-idempotence detection is
heuristic, the describer is asked and the answer is advisory; the conservative
default when in doubt is single-source. Admitted gap: a rule misclassified as
idempotent and duplicated is caught only if a test observes double
application.

::: test
name: a non-idempotent cross-section rule lands once
given: { workspace: fixture_two_modules, edit: non_idempotent_rule_feeding_two_sections }
expect: { placements: 1, referenced_from_second_section: true }
:::

## Human decision points, named honestly

Contradiction refusals and reconciliation confirmations interrupt the
collapsed loop by design; their organic frequency is unknown (Fable 4) and
Phase 7 instruments it. This protocol only guarantees each interruption is
cheap: the exact sentences shown, one question asked, a dismissal remembered.

## Relation to the plan

Gate: the user accepts this protocol including its two admitted
incompletenesses, undetected contradictions on untested behavior and
misclassified idempotence, before any verb implements it. PENDING-S12 and
PENDING-S13 numbers refine k and the capture-verification cadence when the
spikes are finished or re-run; the conservative defaults above hold until
then. The refusal outcomes here (contradiction, reconciliation-pending,
removal-negation-flag) join the same contract-bumped terminal-outcome table
the oracle-integrity draft's amendment note specifies.
