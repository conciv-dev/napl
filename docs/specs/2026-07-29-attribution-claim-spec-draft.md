# Draft: the attribution claim and its layered check

Date: 2026-07-29
Status: Phase 1 deliverable of `2026-07-29-napl-edit-write-plan.md`. This is the
amendment draft for the attribution section of `crates/napl/napl.napl`. It is
authored, not yet generated from; nothing lands in the prompt or the store until
spike S11 reports and the user fixes the open parameters at the bottom. Prose
below the line is written in the prompt's own register so it can be spliced with
minimal rework.

## What this changes and what it deliberately keeps

Today the attribution check is referential only: claimed file paths inside owned
globs, claimed code ranges present in the candidate tree, claimed prompt ranges
present in the normalized body. That check stays, unchanged, as the first layer.
This draft adds the semantic claim on top: what it means for a sentence to own a
span, and a mechanical check that can support or reject that claim without any
model acting as judge.

Kept deliberately: unattributed code stays legal and visible, hover on it stays
empty, and a mapping that is merely referentially valid stays admissible. The new
machinery grades attributions; it does not outlaw the old grade.

---

## Proposed amendment: the attribution claim

An attribution entry may assert more than reference. The full claim is: sentence
S, at its prompt range, is the authoring cause of code span C, and the behavior S
describes is pinned by witness test W. Three parts: a prose span, a code span, a
witness reference into the module's `::: test` cases.

Two grades, recorded per entry and served by the query layer and the lsp:

- `referential`: the existing guarantee only. The ranges exist and the paths are
  owned. Nothing is claimed about meaning. This is the grade of every migrated or
  bulk-added mapping, and of any entry whose author declined the stronger claim.
- `ablation-supported`: the causal check ran and passed. The recorded verdict
  names the sample count n, the generator model identity, the prompt slice hash,
  and the test-set hash it was judged against. A verdict is never a bare boolean.

The causal check, run per claimed entry:

1. Regenerate the module from the current prompt with S present and from the
   same prompt with S removed, blind, n samples per arm. Generators receive only
   the prompt text, never the hypothesis, the expected output, or each other's
   output.
2. Execute W against every sample. Verdicts come from running the code, never
   from any report about it.
3. The claim is supported when W passes in the with-S arm and fails in the
   without-S arm, each side meeting the recorded threshold, and the
   between-arm diff intersects C. Before testing intersection, tokens excluded
   from the between-arm delta are those equal to a token of S under exact
   lexical-token equality by the metric's own tokenizer, never substring or
   stem matching, so "trimmed" in S does not exclude a `trim` call, while a
   sentence cannot steer the geometry by naming the exact tokens of the span
   it wants to own. Because S11's measured rates were scored on the unamended
   metric, the amended metric is re-scored against the archived S11 samples as
   part of the pre-splice probe run, and the parameters section records the
   re-scored rates before anything generates from this spec. The verdict
   records the actual hit region and the ratio of hit region to claimed span,
   so an adversarially inflated C (up to the whole file, which the referential
   layer alone would admit) is visible as a near-zero ratio rather than a free
   pass.

What the check guarantees when it passes: S is causally load-bearing for the
witnessed behavior under the recorded model, and that behavior's implementation
lands in or overlaps C up to test equivalence. What it does not guarantee: that
S describes every line of C, that C contains nothing else, or anything about a
behavior no test exercises. An entry's grade states exactly which guarantee was
earned and under what n and model; the status vocabulary repeats it rather than
folding both grades into one green.

Scoping and staleness: an `ablation-supported` verdict is scoped to its
recorded model identity, prompt slice hash, and test-set hash. The prompt slice
hash is the hash of the exact full prompt body both arms were built from, not a
neighborhood of S: S11 measured 20 percent cross-talk from neighboring
sentences, so necessity is only defined given the rest of the prompt, and a
narrower hash would let later innocent prose additions keep a now-false
certification current. The consequence is accepted and stated: every prompt
edit renders the module's supported verdicts non-current, and re-earning
currency is the explicit re-run the check already defines. Grade and currency
are orthogonal, per the oracle-integrity draft: the grade (referential or
ablation-supported) is a fact about what check ran; currency (current,
prior-oracle, prior-model) is computed at read time by comparing the recorded
hashes and model identity against the present ones, never stored as a
transition. A non-current verdict is served under its recorded conditions,
never as current, never silently re-judged; re-running the check is an
explicit act.

## Proposed test cases

::: test
name: a true claim with a correct witness and span records ablation-supported
given: { workspace: fixture_two_modules, entry: true_claim_with_witness, ablation: run }
expect: { grade: ablation_supported, verdict_records: [n, model, prompt_slice_hash, test_set_hash] }
:::

::: test
name: a confidently-wrong sentence is rejected because its witness fails the with-S arm
given: { workspace: fixture_two_modules, entry: wrong_sentence_pinning_absent_behavior, ablation: run }
expect: { grade: referential, rejection: witness_failed_with_sentence }
:::

::: test
name: a shuffled mapping is rejected on diff geometry
given: { workspace: fixture_two_modules, entry: right_sentence_wrong_span, ablation: run }
expect: { grade: referential, rejection: diff_outside_claimed_span }
:::

::: test
name: a causally inert sentence is rejected because the without-S arm still passes
given: { workspace: fixture_two_modules, entry: freeloader_sentence, ablation: run }
expect: { grade: referential, rejection: witness_passed_without_sentence }
:::

::: test
name: an entry without the stronger claim stays admissible at the referential grade
given: { workspace: fixture_two_modules, entry: referential_only }
expect: { add_outcome: staged, grade: referential }
:::

::: test
name: a generator model change reads as prior-model currency with the grade unchanged
given: { workspace: fixture_two_modules, history: [ablation_supported_entry], event: model_identity_changed }
expect: { grade: ablation_supported, currency: prior_model, rejudged: false, stored_transition: false }
:::

---

## Parameters, decided by the user on 2026-07-29 after S11

- n is 5 samples per arm; the threshold is strict majority, 3 of 5, on each side.
  S11 measured 0/6 false-accept and 0/3 false-reject at these values with margin;
  n of 3 passed but with zero margin, and unanimity falsely rejected a true claim
  on a 20 percent cross-talk leak.
- Diff geometry is region-scoped behavioral delta, not whole-file token delta and
  not changed-line diff; S11 measured those alternatives at 1/3 false-reject and
  5/6 false-accept respectively on identical samples. Production needs AST or
  dataflow slicing to implement the region mapping; this is on the Phase 1
  critical path and its absence is a recorded limit until built.
- Witness-passes-on-artifact is a free layer 0 precondition run before any
  generation; it alone rejected the confidently-wrong case.
- Verdicts are four states, not two: supported, rejected, under-determined (both
  arms fail with geometry hit, meaning the sentence is too vague to pin its own
  witness), and not-run. Under-determined warns and leaves the entry at the
  referential grade; it does not block commit.
- Cadence is on demand before commit, batched over the claims a commit would
  install, roughly ten generator calls per checked claim; not per edit call.
- S11 caveats carried to the honest-limits ledger: the region-scoped metric was
  designed after seeing the token metric fail and is not held out; three true
  claims bound false-reject weakly; single model in all roles; the
  prompt-injection adversary (prose written to steer generators toward passing
  W without true causal support) was never tested. The probe set gating the
  splice into napl.napl therefore includes an injection stimulus and a
  whole-file-span stimulus alongside the S11 cases.
- Post-review additions (2026-07-29 adversarial review): token exclusion and
  hit-region ratio in the geometry check, full-body slice hash, and the
  grade-currency vocabulary above; rejected and pending flag semantics live in
  the oracle-integrity draft and bind here.

## Relation to the plan

Discharges the Phase 1 deliverable "attribution-claim spec". The Phase 2 oracle
rules (frozen test set, witness fails-before passes-after, same-call test-edit
refusal) are referenced here as W's admissibility conditions but specified in
Phase 2. The gate to splice this into `napl.napl` is S11 green at the chosen
parameters, with the decision memo accepted.
