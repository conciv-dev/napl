# Plan: `napl edit` / `napl write`, epistemic core first

Date: 2026-07-29
Status: SUPERSEDED in full by `2026-07-29-references-first-plan.md` after the
bidirectional-references pivot (`2026-07-29-bidirectional-references-pivot.md`).
Retained as the historical record of the epistemic-core sequence; its Phase 1-3
artifacts survive as the lint and audit tiers of the successor plan.
Originally: plan. Successor to `2026-07-29-napl-edit-write-idea.md` (the idea, the
18-spike program, the 12 requirements, both independent reviews). Scope confirmed
by the user: resolve the epistemic core, attribution first, then build
`edit` / `write` / `status` / `commit`. This is not a straight build plan; the
build phases are gated on the core phases and do not start until those gates are
green.

## What this plan builds on

Inputs, all read in full and treated as binding:

- The idea note: 18 spikes (S1-S10, S8b, E1-E3, F1-F4), requirements 1-6 from the
  spike program, requirements 7-12 from the Codex and Fable reviews, and the two
  foundational risks (model-version drift, oracle capture).
- The session handoff: the corrected NAPL model. `.napl` prompts are
  Fable-authored source. `.napl/` records are generated state changed only through
  `add` / `commit`. Agents get no raw file tools inside a generation. There is no
  `gen` command; the loop is status / q / prompt / add / commit.
- The reads-side gaps note (G1-G8, GG1): what an agent needs to navigate the spec
  through the API alone. The writes side cannot be built on a reads side that
  forces grep.

## Ground truth: what NAPL's attribution check actually is

Verified from the language itself (`napl q` / `napl prompt` over
`crates/napl/napl.napl`), because the whole plan pivots on it:

- `napl add --attribution` validates referential integrity only. Every claimed
  file path must lie inside the module's owned globs, every code line range must
  exist in the candidate tree, every prompt line range must exist in the current
  normalized prompt body. A mapping that lies about any of these is
  invalid-candidate.
- There is no semantic check that a prompt sentence actually describes the code
  span it claims. Sentence-to-span correctness is unguarded.
- There is no coverage requirement. Unattributed code lines are legal; LSP hover
  on an unattributed line answers empty by design.
- Staleness is change detection only. Any prompt edit, code transition, or move
  marks the mapping stale; nothing repairs it; `napl add --no-verify` stages
  anyway and records the attribution stale on install. Freshness means "unchanged
  since claimed", never "true".
- The mapping-integrity outcome currently guards surface extraction (glob
  re-exports, macro pub items), not attribution semantics.

Consequence: the Codex #3 gap is real. The reviews' hope that the edit verbs can
"feed the existing attribution validator" buys referential integrity and nothing
more. Semantic sentence-to-span attribution does not exist anywhere in the
language today. The edit/write feature would be the first thing in NAPL to
establish it, so this plan must define how it is established and verified. It
cannot assume a validator that is not there.

## Shape of the plan

Two cross-cutting risk workstreams and seven phases. The workstreams start in
Phase 1 and stay open through the whole plan; every phase gate includes their
current obligations. Phases 1-3 are the epistemic core. Phases 4-6 are the build.
Phase 7 is scale and honesty validation. No build phase begins until Phases 1-3
have passed their gates.

Workstreams:

- WS-D: model-version drift (Fable 7).
- WS-O: oracle capture (Codex 6, requirement 10).

Phases:

1. Attribution semantics: define and prove the claim the edit verbs make.
2. Oracle integrity: differential witness, test immutability, verdict provenance.
3. Conflict and capture protocol: contradiction, reconciliation, removal,
   universality, single-source placement.
4. Store model and edit/write staging: provenance invariants, atomicity, the
   verbs themselves.
5. Placement and synthesis: message to prompt, `napl q` as the placement oracle.
6. Status and commit integration, and the fate of `napl add`.
7. Scale, dogfooding, and the honest-limits ledger.

## Workstream WS-D: model-version drift

Every guarantee in this design rests on "regenerate and check tests" staying
stable over the store's lifetime. S2 showed the regeneration distribution shifts
with prompt specificity, so it shifts with model version: a quiet model upgrade
can turn a years-old green status red, or drift it into a different passing
cluster, for reasons unrelated to any edit. This is a first-class workstream, not
a caveat.

Mitigations and probes, each with an owner phase:

- Verdict provenance (Phase 2): every recorded round-trip verdict carries the
  generator model identity, the prompt slice hash, and the test-set hash it was
  judged against. A verdict is never a bare boolean; it is "passed, under model M,
  against tests T". This is what makes drift observable at all.
- Scoped freshness (Phase 6): `napl status` never reports a verdict as
  unconditionally fresh. Green means "verified under the recorded model". A model
  change demotes every green to a distinct verified-under-prior-model state, which
  is not red and not green. Nothing silently re-judges history.
- Drift canary (Phase 7, probe): a small fixed corpus of committed modules with
  pinned tests is re-regenerated whenever the generator model changes, n regens
  each, measuring pass rate and cluster shift against the recorded verdicts. The
  canary is the empirical answer to "did this upgrade move the distribution",
  gathered before any human decides to re-verify the store.
- Human upgrade gate (Phase 7): re-verifying a store under a new model is an
  explicit human decision informed by the canary, never automatic. The plan does
  not pretend drift can be prevented; it makes drift visible, attributable, and a
  decision instead of a silent rot.

What this does not guarantee: temporal stability itself. A future model may fail
tests an old model passed. The guarantee is narrower and honest: no verdict is
ever presented as valid under conditions it was not checked under.

## Workstream WS-O: oracle capture

If an edit can add, weaken, select, or prompt-inject the `::: test` cases that
validate it, the round-trip is self-certifying (Codex 6). The verdict is only as
good as the oracle's independence.

Mitigations, each with an owner phase:

- Test provenance (Phase 2): `::: test` cases are attributed and versioned like
  any other prompt content. Every verdict records the exact test-set hash it ran
  against.
- Oracle freezing during validation (Phase 2): when an edit's round-trip runs,
  the test set is the store-recorded set as of the start of that validation, not
  the working state the edit may have touched. An edit cannot be judged by tests
  it introduced or modified in the same act.
- Test edits are a distinct act (Phase 4): the edit verbs refuse to modify a
  `::: test` block in the same call that modifies code the block exercises.
  Changing a test is its own verb invocation, flagged distinctly in status, and
  it invalidates (demotes, does not delete) every verdict recorded against the
  prior test-set hash. A human sees "the oracle changed" as its own line item.
- Anti-weakening check (Phase 2, with requirement 8): the differential witness
  discipline. A witness that passed before the edit proves nothing; the required
  witness fails before and passes after, and it must come from the frozen oracle
  or be a new test that is itself flagged as new oracle content for confirmation.

What this does not guarantee: a human who confirms a weakened test set has still
weakened it. The guarantee is that weakening cannot happen inside the loop
without surfacing as an explicit, separately-confirmed oracle change.

## Phase 1: attribution semantics

Goal: define exactly what attribution claim a `napl edit` / `napl write` call
makes, define the check that validates it, and produce empirical evidence that
the check distinguishes true mappings from false ones. This phase discharges
requirement 7 and is the reason the plan exists in this order.

The claim. Each edit call asserts: "sentence S, placed in the prompt, is the
authoring cause of code span C, and the behavior S describes is pinned by witness
test W". Three parts: a prose span, a code span, a witness.

The check, layered:

- Layer 1, referential integrity: the existing `napl add --attribution`
  validation, unchanged. Paths inside owned globs, code ranges exist, prompt
  ranges exist. Necessary, known insufficient.
- Layer 2, causal ablation: regenerate twice from the updated prompt, once with S
  present and once with S removed, blind, outputs independently executed. The
  claim is supported when W passes with S and fails without S, and the diff
  between the two regenerations intersects the claimed span C. This makes the
  sentence causally necessary for the witnessed behavior and localizes its effect
  to the claimed span, without any LLM acting as judge: the generators are LLMs,
  the verdict is test execution plus diff geometry.
- Layer 3, honesty about sampling: regeneration is stochastic, so ablation runs n
  samples per arm (n fixed in this phase by experiment) and the verdict is a
  threshold, not a proof. The recorded attribution state distinguishes
  "ablation-supported (n, model M)" from merely "referentially valid".

What Layer 2 does and does not guarantee, stated in the store's own vocabulary:

- Guarantees: S is causally load-bearing for W's behavior under model M, and that
  behavior's implementation lands in (or overlaps) C up to test equivalence.
- Does not guarantee: that S describes everything in C (spans may contain
  incidental lines), that C contains nothing else, or anything about behaviors no
  test exercises. Unattributed and unwitnessed code remains exactly as unguarded
  as it is today, by design.

Deliverables:

- A written attribution-claim spec (an amendment draft for `napl.napl`'s
  attribution section, authored by Fable, not yet generated from).
- Spike S11: the ablation protocol run against the existing spike stimuli, plus
  adversarial cases: an F2-style confidently-wrong sentence, a shuffled mapping
  (right sentences, wrong spans), and a freeloader sentence (present but causally
  inert). Measured false-accept and false-reject rates at candidate values of n.
- A decision memo choosing n and the verdict threshold, with the measured error
  rates attached, presented to the user.

Gate to leave Phase 1: S11 shows the ablation check rejects the wrong-sentence
and shuffled-mapping cases and accepts the true mappings at the chosen n, with
error rates the user has seen and accepted. The spike-program weaknesses the
reviews flagged (single model in both roles, advocate-designed stimuli) are
addressed here: S11 cases include adversarial constructions designed to make the
check fail, and describer and generator roles are separated where possible.

Human decision point: choice of n, threshold, and whether ablation runs on every
edit or on demand (cost trade). This interrupts nothing yet; it shapes Phase 4.

## Phase 2: oracle integrity

Goal: make the test-pass verdict trustworthy before anything is built on it.
Discharges requirements 5, 8, 10 and the WS-O obligations listed above.

Deliverables:

- Differential witness rule (requirement 8): every edit must name a witness test
  that fails before the edit and passes after it, verified by actually running
  both states, and passes an isolated regeneration from the updated prompt. An
  edit with no failing-before witness is refused with a message telling the agent
  to add the test first, as its own flagged oracle change.
- Coverage honesty (requirement 5): the verdict layer records, per edit, which
  behaviors are witness-pinned. Status reporting (Phase 6) will surface
  "attributed but unwitnessed" as a distinct state rather than folding it into
  green. Coverage is load-bearing and its absence is visible, never faked.
- Verdict provenance record format: model identity, prompt slice hash, test-set
  hash, sample count, per WS-D and WS-O.
- Oracle freezing semantics: the recorded-test-set snapshot rule and the
  same-call refusal rule, written into the attribution-claim spec from Phase 1.

Gate: a design review (Codex or napl-reviewer, read-only) of the combined
Phase 1 + Phase 2 spec finds no way for an edit to validate itself, given the
freezing and witness rules, other than by an explicitly surfaced and confirmed
oracle change. Any found bypass reopens the phase.

## Phase 3: conflict and capture protocol

Goal: fix the protocol for every case where the model layer was shown to be
unreliable or silently opinionated. Discharges requirements 1, 2, 3, 4, 6, 11,
12.

Contradiction detection (requirements 1, 11). S7 and E1 showed agents detect
contradictions and silently resolve them non-deterministically; Codex 2 and
Fable 2 showed the detection itself is a flaky LLM judgment. A semantic oracle is
not available, so the protocol is conservative and admittedly incomplete:

- Layer A, deterministic: two sentences whose witnesses disagree, that is, a new
  edit's witness test fails under the existing committed prompt's recorded
  behavior for the same input surface, or two sentences claim the same witness
  input with different expected outputs. This layer is mechanical, runs on tests
  and recorded verdicts, and never misses within its definition.
- Layer B, advisory LLM screen: k independent samples asked only "do these two
  sentences conflict", any-flag-blocks. False positives interrupt the loop and
  are tolerated as the price of conservatism; the human dismisses them.
- Refusal semantics: anything flagged by either layer is a hard error. The edit
  does not land, nothing is merged, and the message names both sentences and asks
  the human to disambiguate. Never silently merge, never let order or generality
  or recency arbitrate.
- Admitted incompleteness, stated in the spec text itself: a contradiction that
  neither layer catches, on a behavior no test exercises, ships silently, exactly
  as it would today. The protocol guarantees no silent resolution of detected
  conflicts; it does not guarantee detection.

Reconciliation surfacing (requirement 2). When synthesis rewrites existing prose
to absorb a new sentence (the S9 case), the rewrite is presented as a before and
after diff of the affected prompt lines and requires author confirmation before
staging. Specificity-wins is a proposal, never a decision.

Removal context (requirement 3). A removal edit feeds the describer the current
spec prose for the owning section (via the working-tree read mode, see Phase 5
prerequisites) so it deletes the responsible sentence. A removal that would land
as an added negation ("do not X") is detected lexically as a heuristic and
flagged for confirmation.

Universality-constrained capture (requirements 4 and 12). The describer
instruction demands universal rules, no example values, no invented conditionals,
which F4B measured as raising capture from 3/5 to 5/5. Requirement 12's
correction: a condition explicitly present in the author's message, or exercised
by a distinguishing witness test, must be preserved verbatim, never flattened.
Probe in this phase: a genuinely-conditional stimulus run through the constrained
describer, verifying the condition survives.

Single-source placement (requirement 6). A rule that is non-idempotent and
relevant to more than one section must be placed once and referenced, never
duplicated (E2). Detection of non-idempotence is heuristic (the describer is
asked; the answer is advisory) and the conservative default when in doubt is
single-source. Admitted gap: a wrongly-classified idempotent rule that gets
duplicated is caught only if a test observes double application.

Deliverables: the protocol spec covering all six behaviors above, plus probe
results for Layer B flakiness (measured any-flag rate on non-conflicting pairs,
to size the false-positive interruption cost) and the requirement-12 probe.

Gate: the user reviews and accepts the protocol, including its two admitted
incompletenesses (undetected contradictions on untested behavior, misclassified
idempotence), before any verb is built to implement it.

Human decision points, named honestly: contradiction refusals (requirement 1) and
reconciliation confirmations (requirement 2) interrupt the collapsed loop by
design. Their organic frequency is unknown (Fable 4). Phase 7 instruments it;
this phase only guarantees the interruptions are cheap to answer (both sentences
shown, one question asked).

## Phase 4: store model and edit/write staging

Goal: the data model and the verbs. Discharges requirement 9 and turns the
Phase 1-3 specs into behavior. This is the first phase that changes code, and per
the NAPL model it proceeds by Fable authoring the `napl.napl` amendments and opus
regenerating through the guarded `add` / `commit` path. No hand-written source.

Provenance invariants (requirement 9), specified before the verbs:

- Attribution is an order-independent set of span-to-span links, never a temporal
  edit log (the idea note's guardrail). Edit sequence must not leak into
  identity.
- Supersession: a new sentence that replaces an old one transfers the old
  sentence's links or retires them; both outcomes are explicit states.
- Overlap: two links claiming intersecting code spans are legal only when their
  witnesses are disjoint or shared deliberately; otherwise flagged.
- Split and merge of spans under later edits preserve link identity or retire it
  explicitly; a link never silently re-targets.
- Deletion: removing a sentence retires its links and its witnesses' pinned
  status; the code span becomes unattributed, which is legal and visible.
- Atomic recovery: one edit call touches code, prompt, and `.napl/` staging. The
  staging write is journaled so a partial landing (crash between the three) is
  detected on the next command and either completed or rolled back as a unit.
  No state where code changed but the sentence or the link did not.

The verbs:

- `napl edit` and `napl write` with the Claude Code Edit/Write signatures plus a
  required message. Each call stages incrementally into `.napl/`: code span,
  message sentence, link, witness reference, verdict-pending marker.
- Validation per call: referential integrity immediately; witness
  fail-before/pass-after immediately; ablation per the Phase 1 decision
  (every-call or deferred-to-status, as the user chose).
- Refusals per Phase 3: contradiction flags, same-call test modification, missing
  witness.
- Inside a generation the agent has only these verbs plus the read API. The raw
  file door closes for code; this is the structural enforcement the motivating
  incident demands.

Deliverables: `napl.napl` amendments for the store model and both verbs, with
`::: test` cases pinning the invariants above (including a crash-recovery case
and an order-independence case: same edits, two orders, byte-identical store
state), regenerated and green.

Gate: full battery green, the order-independence test green, and a napl-reviewer
read-only pass on the diff against the Phase 1-3 specs.

## Phase 5: placement and synthesis

Goal: message to prompt. The sentence lands in the right section as coherent
prose, not an append log. Grounded in S4 (placement and coherent merge, 3/3),
S9 (reconciling merge), S10 (cross-section).

Prerequisite reads gaps, from the gaps note, scoped honestly:

- Hard prerequisites, closed in this phase: GG1 (working-tree read mode for
  `napl q` / `napl prompt`, without which no verb can see the spec it is
  amending), G3 (byte-exact span retrieval, without which no deterministic
  splice), G8 (pre-add validation of the amended prompt).
- Wanted but deferrable, tracked not blocked: G1, G2 (reverse lookup and note
  addressability improve removal and placement quality), G7 (agent-callable LSP
  transport), G4, G5, G6 (data-flow, impact, conformance-by-concept queries).

Mechanism:

- `napl q` is the placement oracle: the section structure answers "which section
  does this sentence belong to", the analog of code placement routing output to
  crates and files. The S4 edge is acknowledged: the spike stimuli named their own
  home. Placement here must work when they do not, so the oracle proposal is
  checked by a blind second placement sample; disagreement surfaces to the author
  rather than auto-resolving.
- Synthesis merges the sentence into the section's prose coherently. Every merge
  that rewrites existing sentences goes through the Phase 3 reconciliation
  confirmation. Cross-section rules obey single-source placement per Phase 3.

Deliverables: working-tree read mode, byte-exact retrieval, pre-add lint, the
placement and synthesis path inside the verbs, all via prompt amendments and
guarded regeneration. Probe: an S4-class battery where stimuli do not name their
home section.

Gate: the placement probe green, and the module-name amendment from the parked
Thread A re-derivable through the API alone (the gaps note's own success
criterion: no grep needed to author it).

## Phase 6: status, commit, and the fate of `napl add`

Goal: close the loop `edit/write -> status -> commit`.

Status integration:

- `napl status` reports, per module: referential integrity, witness state per
  link (fail-before/pass-after recorded), ablation state (supported, pending, or
  not-run, with n and model), coverage honesty (attributed-unwitnessed spans),
  oracle changes awaiting confirmation, contradiction and reconciliation flags
  awaiting a human, and verdict provenance scoping per WS-D
  (verified-under-prior-model is its own state, not green, not red).
- Green means: all links referentially valid, all witnesses green, no pending
  flags, verdicts current under the present model. Green does not claim semantic
  truth beyond what Phase 1 defined, and the status vocabulary says so.

Commit integration:

- `napl commit` re-runs the frozen-oracle test set and the referential check,
  installs the accrued attribution set, and records verdict provenance into the
  store. Commit refuses on any pending human flag. The transition remains the
  single guarded door it is today.

The fate of `napl add`:

- `add` does not disappear in this plan. It becomes the internal primitive the
  verbs stage through, and it remains externally available for bulk adoption and
  migration of existing modules, where per-edit capture never happened and only
  referential integrity plus `--no-verify` staleness semantics are claimable.
  The two attribution grades (ablation-supported vs referential-only) keep
  migrated history honest next to verb-authored history.
- Human decision point, presented at this phase's end: whether external `add`
  eventually gets deprecated for authored modules or stays as the escape hatch.
  The plan does not predecide this.

Deliverables: status and commit amendments, regeneration, and an end-to-end
walkthrough: a real small edit taken from message to committed store purely
through the verbs, with the transcript preserved as documentation.

Gate: the walkthrough succeeds with every state transition visible in status,
and commit refuses correctly when a flag is artificially left pending.

## Phase 7: scale, dogfooding, and the honest-limits ledger

Goal: probe the admitted frontier and measure what the loop feels like, before
any claim that this is the default authoring path.

- Scale probe (F3 caveat): one real module of attribution.rs-like size authored
  or re-authored through the verbs, targeting the order-of-50-rules regime the
  spikes never reached. Measured: witness pass rates, ablation error rates at
  scale, placement quality, and where the first cracks appear. Cracks are
  findings, not failures of the plan; they bound the recommended module size.
- Interruption frequency (Fable 4): instrument contradiction refusals and
  reconciliation confirmations during the scale probe. If the collapsed loop is
  interrupted often enough to be uncollapsed in practice, that is reported as a
  result, with the raw counts.
- WS-D canary: stand up the drift canary corpus and run it once against a second
  model version if one is available, establishing the baseline shift measurement.
- The honest-limits ledger, a standing section in the final feature doc listing
  what remains unguarded, carried from the phases above: behaviors with no
  witness, contradictions below both detection layers, misclassified idempotence,
  ablation's sampling error, spans containing incidental unclaimed lines,
  equally-general contradictions (refused, never resolved, so authoring them
  stays a human problem), scale beyond the probe, and drift under future models
  pending the canary policy. Every entry names the phase that chose to accept it.

Gate: the ledger reviewed and accepted by the user. That acceptance, not any
green status, is what closes the plan.

## Requirement and risk traceability

| Item | Source | Phase | Acceptance criterion |
| --- | --- | --- | --- |
| 1 contradiction detection | S7, E1 | 3, enforced 4 | Flagged conflicts hard-error and require human disambiguation; no merge path exists; Layer A cases have deterministic tests |
| 2 reconciliation surfacing | S9 | 3, enforced 5 | Every prose rewrite shows a before/after diff and blocks staging until confirmed |
| 3 removal needs current spec | F1 | 3, enforced 5 | Removal describer receives working-tree section prose; added-negation heuristic flags; F1-style probe deletes the sentence, not appends |
| 4 universality-constrained capture | E3, F4B | 3 | Constrained describer instruction shipped; capture probe at or above the F4B 5/5 result on the F4 stimuli |
| 5 test-pass verdict, coverage load-bearing | S6, F2, F4A | 2, surfaced 6 | Witness rule enforced; unwitnessed attributed spans reported as their own status state, never folded into green |
| 6 single-source placement | E2, S10 | 3, enforced 5 | Non-idempotent cross-section rules land once; E2-style probe shows no duplicated live imperative |
| 7 round-trip is not attribution | Codex 1, 3 | 1 | Attribution claim spec written; ablation check rejects wrong-sentence and shuffled mappings in S11 at user-accepted error rates |
| 8 differential witness | Codex 1 | 2 | Every edit requires a fail-before/pass-after witness verified by execution; witnessless edits refused |
| 9 provenance invariants, atomic recovery | Codex 3 | 4 | Supersession, overlap, split/merge, deletion states pinned by tests; crash-recovery test green; order-independence test green |
| 10 oracle immutability | Codex 6 | 2, enforced 4 | Frozen-oracle rule and same-call refusal implemented; review gate finds no self-certification path |
| 11 contradiction detection is flaky | Codex 2, Fable 2 | 3 | Two-layer conservative protocol with measured Layer B flag rates; incompleteness stated in the spec text |
| 12 universality can corrupt conditionals | Fable 6 | 3 | Message-stated and test-exercised conditions preserved; conditional-stimulus probe green |
| Risk: model-version drift | Fable 7 | WS-D, phases 2, 6, 7 | Verdict provenance recorded; scoped freshness states in status; canary corpus stood up with baseline measurement |
| Risk: oracle capture | Codex 6 | WS-O, phases 2, 4 | Test provenance, freezing, distinct oracle-change flagging all enforced; adversarial review gate passed |

## Sequencing summary

Phase 1 before everything, because until the attribution claim is defined and
its check shown to discriminate, the feature's central promise is a label.
Phase 2 next, because every later verdict leans on the oracle. Phase 3 before the
verbs, because the verbs' refusal behavior is the protocol. Phases 4-6 build in
dependency order: store and verbs, then placement (which needs the reads-side
prerequisites), then the loop's public face. Phase 7 last, because scale and
interruption-frequency numbers are only honest when gathered on the real thing.
Fable authors every `.napl` amendment; opus regenerates every module through
`add` / `commit`; no phase hand-edits generated source or `.napl/` records.
