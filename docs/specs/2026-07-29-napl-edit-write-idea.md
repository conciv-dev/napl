# Idea: `napl edit` / `napl write` with intent messages

Date: 2026-07-29
Status: brainstorm. An 18-spike program (S1-S10, S8b, E1-E3, F1-F4) validated the
MODEL-FAITHFULNESS half only: does regeneration reproduce an edit's behavior, on
small, well-specified, single-model cases. Two independent reviews (Codex, a
fable-model agent) found the note OVERCLAIMED: the round-trip proves
test-conformance, not attribution correctness, and proves nothing where a behavior
is untested. The epistemic core (attribution integrity, test-oracle trust, temporal
stability under model drift, deterministic contradiction detection) is unbuilt and
unproven. NOT "sound to build" yet; see "Independent review (Codex + Fable)". The
earlier "grounded in truth / zero unknowns" framing is retracted. Not scheduled.

## Spike result (2026-07-29)

A throwaway spike tested the one risky claim: does regenerating from the
message-augmented prompt reproduce the edit? Two blind opus generators, each given
only its prompt (neither told the hypothesis, the expected output, or what the
other received); outputs independently re-run, not self-reported.

- Positive (base spec + the accreted sentence "Leading and trailing whitespace in
  the name is trimmed before use") regenerated `` `Hello, ${name.trim()}!` ``;
  `greet("  Ada  ")` returned `"Hello, Ada!"`. Round-trip PASS.
- Negative control (base spec + vague "improve the function") regenerated
  `` `Hello, ${name}!` ``; `greet("  Ada  ")` returned `"Hello,   Ada  !"`.
  Round-trip correctly FAILED to attribute. The check is not a rubber stamp.

Verdict: the mechanism holds for a specific, declarative, single-implementation
delta. It does NOT establish that arbitrary edits reduce to faithful sentences,
that under-specified edits round-trip, or that regeneration is deterministic at
scale. Next risk to probe: a specific-sounding but under-determining message
(several valid implementations), where the PASS/FAIL verdict may itself be
non-reproducible. That is the empirical form of the prose-placement/faithfulness
hard part below.

## The move

Inside a generation, the agent loses raw file tools. The only way to mutate code
is `napl edit` / `napl write` -- same signature as the Claude Code Edit/Write
tools -- plus a required `message`.

The message is not metadata. **The message is a prompt sentence.** Each call does
three things at once:

1. changes the code,
2. attributes that code span to the sentence,
3. writes the sentence into the owning `.napl` markdown at its placement.

## Why it matters

- **Attribution by construction.** Provenance is captured at the moment of the
  edit, at peak context (the agent knows why it is making this exact change),
  instead of reconstructed into one big map at the end of a run. That end-of-run
  map is today's `mapping-integrity` failure class; this removes it.
- **The prompt accretes from messages.** This is the `src -> napl` direction made
  concrete, one sentence at a time, closing the loop with `napl -> src`. You never
  author the prompt and the code separately; you make attributed edits with intent,
  and both materialize together.
- **Enforcement is structural, not policed.** With no raw-edit door, "hand-edited
  code" stops existing as a state. Today it is only caught after the fact (commit
  re-verifies, `status` flags DRIFT). Motivating incident, this session: the
  generation agent hand-patched `crates/napl/src/attribution.rs` and other files
  with raw tools, reaching around the language -- the exact thing NAPL exists to
  forbid. A napl-only write surface makes that impossible rather than detectable.

## What makes it true, not just labeling

The connection is verified by **round-trip**: after an edit lands its sentence in
the prompt, regenerating from that updated prompt must reproduce the exact code the
edit made. Mismatch -> reject as `mapping-integrity`. So the message can never
drift from the code; the language proves the English and the code say the same
thing, at edit time, for free.

## The collapsed workflow (the point)

The edit verbs stage into the store as they go: each `napl edit` / `napl write`
writes its (code span + message sentence + attribution) into `.napl/` incrementally.
So the current flow -- author a candidate directory, hand-build an attribution map,
`napl add <dir> --attribution <map>`, `napl commit` -- collapses. There is no
attribution map to assemble because attribution accrued edit by edit. The agent's
entire loop becomes:

```
napl edit / napl write  (with messages)   -> code + prompt + store updated, attribution captured
napl status                               -> all green: attribution fresh, round-trip holds, no drift
napl commit                               -> guarded transition into the store
```

`napl add` disappears or becomes internal to the edit verbs. The agent never
handles attribution as a separate artifact; it edits with intent, watches status go
green, and commits. The "prove the connection" layer is free because proving it is
the act of editing.

## Placement via `napl q`

`napl q` is the placement oracle: it knows the section structure, so "which section
does this sentence belong to" is answerable, the same way placement already routes
code to the right crate/file. `napl q` solves the location; the residual craft is
synthesis -- merging a local sentence into that section's prose coherently rather
than appending (see the hard part below).

## Spike 2 result: under-determining messages (2026-07-29)

Same edit, two messages, 5 blind regens each (10 total), all `greet("")` behaviors
independently re-executed.

- Arm A, under-determining ("an empty name is handled gracefully"): SCATTERED but
  clustered, 2 distinct behaviors -- `Hello, there!` (3/5) vs `Hello, !` (2/5).
  Both defensible, no tiebreaker in the spec, so a blind regen lands on either and
  an exact-match round-trip verdict is genuinely flaky.
- Arm B, well-specified ("if empty or only whitespace, throw an Error with message
  `name is required`"): CONVERGED, 1 distinct (5/5 exact throw).

Reproducibility depends on message specificity, but under-determination is not
catastrophic: models cluster on a few shared defaults rather than scattering freely.
Exact-match round-trip breaks on vague messages; a message that pins observable
behavior converges perfectly.

### The resolution: the `::: test` cases ARE the equivalence class

The report's "two fixes" (force determinate messages, or accept an equivalence
class) collapse into one, because NAPL already has the equivalence class: the
round-trip check should be "regenerating from the updated prompt passes the same
`::: test` cases", NOT "regeneration produces identical code". Then:

- A behavior nobody tested (empty-name here) is a dimension the author did not care
  about, so any clustered variant is acceptable -- free, not flaky.
- A behavior the author cares about carries a test, which forces determinacy exactly
  where it matters; a wrong variant fails loudly.

So the edit verb does not need maximally-precise prose everywhere, only enough that
the tests pin what matters. The two spikes together: the message carries intent,
the tests define "reproduced". Exact-match was the wrong bar; test-pass is the right
one, and it is already the NAPL gate.

## Spike battery S3-S6 (2026-07-29): what is now grounded

Four more blind spikes, each independently re-executing generated code.

- S3 capture: an agent shown only its own edit self-authored a faithful message,
  3/3 atomic edits reproduced (trim, empty-throw, truncate), including the exact
  error string. Edge: a natural-language sentence silently drops operation ORDER /
  compositional detail (the trim+cap edit named both ops but not their order; it
  passed only because the regen picked the same order and the probe could not catch
  a wrong one).
- S4 placement/synthesis: 3 blind mergers all placed a new sentence in the correct
  section, rewrote coherently (no append-log), and round-trip survived with
  pre-existing behaviors intact, 3/3. Edge: the stimulus named its own home and
  sections were short and non-conflicting.
- S5 accretion/order: three accreted sentences regenerated all behaviors, 6/6, and
  swapping sentence order changed nothing, consistent with attribution as an
  unordered set. Edge: the edits were near-orthogonal; conflicting/overlapping edits
  untested.
- S6 verdict: a 2x2 of two cluster variants against an agnostic and a pinning test
  suite confirmed test-pass is free where untested (both variants pass) and
  discriminating where pinned (conforming passes, non-conforming fails). Load-bearing
  result: a blind regen with DIFFERENT code passed the pinning test, so the verdict
  rewards behavioral conformance, not code identity.

Grounded regime: atomic, non-conflicting, test-pinned edits, the common case. The
model-dependent half of the idea holds there: capture (S3), regeneration (S1),
accretion (S5), placement (S4), and the verdict relation (S6) are all green.

The single unproven frontier, pointed at by S3, S4, and S5 alike: COMPOSITION AND
CONFLICT, what happens when edits or sentences interact (operation order inside one
message, overlapping/contradictory edits, a sentence that conflicts with existing
prose or spans sections). That is the honest boundary of what the spikes establish.

## Frontier battery S7-S10 (2026-07-29): composition and conflict

The one unproven frontier was composition and conflict. Four spikes, each with a
probe able to detect its failure, blind generators, independent re-execution.

- S7 conflicting messages: two directly contradictory bullets on the empty-name
  case. Order did NOT arbitrate (agents invoked opposite first-wins/last-wins
  rationales to reach the same answer). A semantic prior (empty-guard reads as
  validation) pulled 7/8 to throw, but the return-first arm SPLIT 3/1, so identical
  prompts were non-deterministic. All 8 agents detected the contradiction and
  silently shipped a resolution anyway. Requirement: a detected contradiction must
  be a hard error that refuses until a human disambiguates. This is the one finding
  that demands a guard rather than relying on the test-pass verdict, because it sits
  upstream of regeneration.
- S8b order-sensitive composition (corrected re-run; the first S8 accidentally chose
  a title-case composition whose two orderings are the same function): edit was trim
  THEN slice(0,3), probe greet('  abcdef') distinguishes trim-then-slice ('abc') from
  slice-then-trim ('a'). 5/5 blind regens produced 'Hello, abc!'. The describer's
  sentence pinned order via clause sequence and the referential "its first three
  characters" (the trimmed name's). NL CAN carry observable order; residual risk is
  a vaguer describer sentence with no referential anchor.
- S9 contradictory prose merge: a new sentence contradicting an existing "used
  exactly as provided" clause. 4/4 mergers reconciled (rewrote the absolute claim
  into a scoped one), none left a standing contradiction, regen deterministic. They
  resolved by silently favoring the more specific rule; a robust edit verb should
  still surface the detected conflict for author confirmation. Untested: two
  equally-general mutually-exclusive claims.
- S10 cross-section sentence: a shared trim rule feeding both greeting and
  validation. 4/4 both behaviors reproduced. Placement varied (mostly duplicated in
  both sections), but duplication did not cause double-application because trim is
  idempotent and regens collapsed it to one call. Untested: a non-idempotent
  cross-section rule, where duplicate-in-both could drift.

## Verdict of the full battery

Grounded in 11 spikes: the model-dependent half of the idea works across capture,
regeneration, accretion, placement, order, and the verdict relation. The single
requirement the spikes impose is contradiction detection (S7): when two messages
conflict, refuse rather than let a semantic prior silently and non-deterministically
pick. Everything else is absorbed by the round-trip law "regen passes the same
`::: test` cases": order, under-determination, variant code, and duplicated prose are
all free where no test cares and sharp where one pins the behavior.

Two guards the build must carry: (1) contradiction detection between messages (S7);
(2) surface reconciliations for author confirmation rather than silently resolving
(S9). The round-trip verdict is test-pass, not code identity (S6).

Residual untested edges, none disproven: describer vagueness leaving order unpinned
(mitigated by tests), equally-general mutually-exclusive contradictions, and
non-idempotent cross-section rules.

## Edge and closing battery: E1-E3, F1-F4 (2026-07-29)

- E1 equally-general contradiction: 4/4 mergers silently picked the newer sentence;
  the winner tracked presentation order, not truth (they hedged but committed). Same
  class as S7, must be surfaced or refused, not merged.
- E2 non-idempotent cross-section: applied exactly once 4/4, but only because the
  mergers reflexively hoisted the rule to one shared statement and pre-baked the
  result; a genuinely duplicated live imperative would still double. Rule:
  non-idempotent cross-section transforms need single-source placement.
- E3 describer order: 5/5 pinned operation order unaided, so order-drop is NOT the
  risk. But 2/5 over-narrowed an unconditional rule into a conditional/example-bound
  one. New risk surfaced: unconditional-capture.
- F1 deletion: removing a sentence removes the behavior (3/3 regens honored the
  absence). But 0/3 diff-only describers framed it as a removal; all wrote an added
  negative ("insert verbatim"). Rule: a removal must feed the describer the current
  spec so it deletes the responsible sentence instead of appending a negation.
- F2 mismatched message: 4/4 regens implemented the confidently-wrong message and
  failed the edit's test. The test-pass verdict rejects a wrong message 100%, more
  reliably than a vague one (a specific lie steers regen to a consistent wrong
  behavior the test nails).
- F3 scale: 4/4 blind regens of a 10-rule module passed all 13 assertions (52/52),
  including the singular/plural boundary, ignored-empty-add, and immutability.
  Faithfulness held at moderate scale. Caveat: well-specified module, n=4, not proven
  at 50 rules or vague specs.
- F4 unconditional-capture: (A) the verdict catches over-narrowing (the conditional
  variant fails a general-case test) but only where a test exercises the general
  case; (B) instructing the describer to state a UNIVERSAL rule (no examples, no
  conditionals) raised capture from 3/5 to 5/5, removing the leak at the source.

## Design requirements the 18-spike program earned

The idea is empirically sound. The spikes convert its risks into six concrete build
requirements:

1. Contradiction detection (S7, E1): conflicting messages do not resolve by order or
   by generality; agents silently pick via a semantic prior or recency,
   non-deterministically. Detect and surface for a human decision; never silently
   merge.
2. Reconciliation surfacing (S9): even a successful reconciliation silently applies
   "specificity wins"; surface it for author confirmation.
3. Removal needs current-spec context (F1): the describer must see the current spec
   so a removal deletes the responsible sentence instead of appending a "do not X"
   negation that bloats and contradicts the spec.
4. Universality-constrained capture (E3, F4B): instruct the describer to state
   universal rules with no example values and no conditionals; this raised capture
   from 3/5 to 5/5.
5. Test-pass is the verdict and coverage is load-bearing (S6, F2, F4A): round-trip is
   "regen passes the same tests", not code identity. It catches lies (F2, 4/4) and
   over-narrowing (F4A) only where a test exercises the behavior. The verb should
   require a general-case test for each cared-about behavior.
6. Single-source placement for non-idempotent cross-section rules (E2, S10).

Grounded and working across the program: capture (S3, S8b, E3), regeneration
including at moderate scale (S1, F3), order-independent accretion (S5), placement and
coherent synthesis (S4, S9, S10), deletion (F1), and the verdict relation (S6, F2,
F4A).

Residual edges, now by-design or extrapolation rather than open unknowns:
- Coverage-dependence: a behavior with no test is unprotected. This is the intended
  "free where untested" property (requirement 5), not a defect.
- Scale beyond ~10 rules and genuinely ambiguous specs (F3 caveat): the expected
  first cracks, untested at 50 rules.

Verdict (revised after independent review): the MECHANISM is promising and the
test-pass equivalence-class insight is real, but this is NOT yet sound to build. The
spikes ground model faithfulness only; the epistemic core is unbuilt and unproven.

## Independent review (Codex + Fable), 2026-07-29

Two read-only reviews converged: the 18 spikes validate model faithfulness on small,
well-specified, single-model cases, but the note overclaimed by calling that proof of
the connection. What the spikes did NOT establish, and the build must address:

7. Round-trip proves test-conformance, not attribution (Codex 1, 3). Two different
   implementations pass the same incomplete tests; the round-trip validates the
   PROGRAM, never the claimed sentence-to-span mapping. Attribution correctness is a
   SEPARATE guard. Crucially, NAPL already owns that guard: the recorded attribution
   document, the commit-time validation of every attribution claim against the actual
   bytes (mapping-integrity), and the LSP hover/blame layer. The edit+message idea
   must feed THAT existing attribution validator, not lean on round-trip. Open
   question to settle first: how strong is NAPL's current attribution check, does it
   prove sentence-to-span or only that claimed spans exist and cover the code?
8. Differential witness per edit (Codex 1): a protected test that FAILS before the
   edit and PASSES both the edit and an isolated regeneration; test-weakening must not
   be allowed to validate.
9. Provenance invariants (Codex 3) for supersession, overlap, split/merge, deletion,
   plus atomic recovery when code, prompt, and .napl/ updates only partially land.
10. Test-oracle immutability / anti-gaming (Codex 6): if an edit can add, weaken,
    select, or prompt-inject the ::: test cases that validate it, the round-trip is
    self-certifying. Needs test provenance, isolation, immutability during validation.
11. Contradiction detection is itself a flaky LLM judgment (Codex 2, Fable 2): S7
    showed agents detect one obvious contradiction yet resolve non-deterministically.
    Requirement 1 relocates the flakiness; a false negative is worse than status quo.
    Needs a conservative protocol that admits incompleteness, not a semantic oracle.
12. Universality instruction can corrupt genuinely conditional specs (Fable 6):
    requirement 4 forces universal prose to fix accidental over-narrowing, but real
    behavior is often correctly conditional; flattening it produces false universals.

Two foundational risks the note omitted, each attacking the round-trip epistemically:
- Model-version drift (Fable 7): every guarantee rests on "regenerate and check tests"
  being stable over the store's lifetime. S2 showed the regeneration distribution
  shifts with prompt specificity, so it shifts with model version: a quiet upgrade can
  turn a years-old green status red, or drift it into a different passing cluster, for
  reasons unrelated to any edit. The epistemic foundation is not temporally stable.
- Oracle capture (Codex 6, requirement 10).

Also: the collapsed loop is less collapsed than drawn, requirements 1 and 2 insert
human decision points whose organic frequency is untested (Fable 4). And the empirical
framing overreached, single model as both generator and describer, n=3-8, toy stimuli,
spikes designed by the thesis's advocate (Codex 5, Fable 5).

## The hard part left: prose placement

A message is local ("trim whitespace here"); the prompt is a coherent spec, not a
changelog of edit-notes. NAPL already has placement for *code* (which crate/file a
module's output lands in). This needs the analog for *prose*: which section a new
sentence joins, so the markdown stays a readable spec instead of an append log.

## Guardrail

The accumulated attribution must stay an order-independent **set** of span-to-span
links, never a temporal edit log. The moment edit *sequence* leaks into identity,
the "transient state never becomes history" law is violated.

## Relation to the other two notes

- `2026-07-29-prompt-authoring-api-gaps.md` is the **reads** side: an agent should
  navigate the spec through the API, not by grepping. This is the **writes** side:
  an agent should mutate code through the API, not with raw file tools. Same
  principle, both directions.
- Echoes the retired `napl gen`, which handed a prompt to a coding agent that
  emitted code and attribution together. This is that idea refactored into
  fine-grained, verifiable CLI primitives instead of one black box.
