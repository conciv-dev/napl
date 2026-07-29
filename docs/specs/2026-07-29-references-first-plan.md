# Plan: references first, the squiggly as the product

Date: 2026-07-29
Status: THE PLAN. Supersedes `2026-07-29-napl-edit-write-plan.md` in full. It
serves the product redefinition in
`2026-07-29-bidirectional-references-pivot.md`, which is binding: no single
source of truth, markdown and src both truth, both editable by human or LLM,
best-effort sync with auto-recovery, hand edits legal and tracked. The guarded
`add` / `commit` store keeps every current guarantee; everything new feeds it
and nothing bypasses it. The epistemic-core drafts
(`2026-07-29-attribution-claim-spec-draft.md`,
`2026-07-29-oracle-integrity-spec-draft.md`,
`2026-07-29-conflict-capture-protocol-draft.md`) and the S11 ablation report
are retained as the opt-in lint and audit tiers, never the write path.

## What changed and why the old plan is superseded

The old plan was gate-first: no verb could be built until attribution
semantics, oracle integrity, and the conflict protocol had passed their gates,
because the verbs were going to make a semantic claim and the claim had to be
proven checkable first. The pivot removes the semantic claim from the write
path entirely. A reference is a claim with provenance and freshness, not a
verified mapping; the tools that record it are fully deterministic, no model
in the loop, and validate existence and placement only. Everything semantic
becomes opt-in lint with a visible price, and the expensive causal audit
becomes an on-demand gold stamp. So the epistemic phases stop being a runway
and become later, separately shippable tiers, and the build starts now.

This plan is therefore build-first and short-runway. Phases 1 through 4 are
the product: reference records, the capture verbs, diagnostics publication,
and edit pricing. Each is a small `napl.napl` amendment plus one guarded opus
regeneration, independently shippable, pinned by `::: test` cases. Phase 5 is
the lint tier. Phase 6 is the audit tier, explicitly optional, gated by its
own scale probe rather than gating anything else.

## Ground truth: the mechanism as it exists today

Verified from the language itself (`napl q` piped to `napl prompt
--allow-stale` over `crates/napl/napl.napl`), because the plan builds directly
on these seams:

- Attribution rides the staged record; there is no other write path for it.
  `napl add --attribution` validates every claim referentially: file paths
  inside the module's owned globs, code line ranges present in the candidate
  tree, prompt line ranges present in the current normalized prompt body. A
  mapping that lies is `invalid-candidate`. File-less law entries are legal.
- Staleness is change detection only: any prompt edit, code transition, or
  move marks a mapping stale; nothing repairs it; `--no-verify` stages anyway
  and records stale on install. Status reports fresh, stale, or absent with a
  machine-readable fix directive.
- The LSP is pure reads over committed records: hover, definition,
  references, code lens, both directions across the mapping. Stale is served
  marked stale; missing records answer empty, never error. It does not
  publish diagnostics today; that is the gap Phase 3 closes.
- The usage-envelope seam exists end to end: `napl add --usage` attaches
  evidence, evidence validators are a registry keyed by media type (Claude
  CLI JSON envelope first), absent telemetry is `unavailable` and never zero,
  telemetry never enters identity, and `napl cost` is a pure calculation over
  an explicit receipt set and a pinned pricing-table provenance object.
- Terminal outcomes are a closed table with pinned exit codes. New outcomes
  ride a CONTRACT_VERSION bump; `mapping-integrity` names surface-extraction
  and name-validation violations today and is never reused for new meanings.
- The reads side has known gaps (`2026-07-29-prompt-authoring-api-gaps.md`):
  the query surface serves committed content, not the working tree (GG1),
  `napl prompt` renders reflowed prose rather than byte-exact spans (G3), and
  there is no pre-add validation of an edited prompt (G8). The capture verbs
  cannot exist without these three; they are folded into Phase 2 and only
  there. G1, G2, G4, G5, G6, G7 stay tracked in the gaps note, wanted but not
  blocking.

## Standing rules for every phase

- `.napl` prompts are Fable-authored source. `.napl/` records are generated
  state changed only through `add` / `commit`. Every module regeneration is
  performed by an opus agent through the guarded path. No phase hand-edits
  generated source or `.napl/` records.
- Every new refusal or outcome joins the closed terminal-outcome table with a
  pinned exit code and rides a CONTRACT_VERSION bump. `mapping-integrity` is
  never reused for a new meaning.
- Every phase ships with `::: test` cases in the amendment, pinning the new
  behavior before the regeneration runs.
- Nothing in Phases 1 through 4 invokes a model, reads a clock in a semantic
  path, or regenerates anything. The determinism contract applies to the new
  machinery exactly as it applies to the old.

## Phase 1: reference records in the store

Goal: the store can hold a bidirectional reference with provenance, and
staleness covers both ends including working-tree drift.

The record. An attribution entry grows into a reference entry:

- a direction: prompt-to-code (a markdown line range naming code line ranges)
  or code-to-prompt (a code line range naming a markdown sentence span). The
  existing entries read as prompt-to-code unchanged; migration is a reading,
  not a rewrite.
- a provenance block, compiler-recorded at staging time from what the caller
  supplied through the usage seam: recording model identity, timestamp, tool
  version, and an optional usage-envelope reference. Absent fields are
  `unavailable`, never zero, never invented. Provenance is display and
  pricing metadata, never identity, exactly like telemetry today.
- validation exactly as strong as today and no stronger: referential only.
  Paths inside placement, ranges exist. Nothing semantic is checked and the
  record vocabulary does not imply otherwise.

Staleness on both ends. Today staleness responds to prompt edits, transitions,
and moves. This phase extends the fact to working-tree drift on either end,
computed at read time rather than stored: a reference whose code side no
longer matches the committed bytes (the hand edit the pivot legalizes) or
whose prompt side changed in the working tree reads stale, on both endpoints.
Nothing repairs, nothing polices; a hand edit is drift like any other, visible
through the same diff and status machinery, healable by restore or by
re-affirming the reference.

Deliverables: one amendment to the attribution contract section of
`napl.napl` with `::: test` cases pinning at least: a code-to-prompt entry
staged and served with its direction; provenance served on query and hover;
absent provenance reading `unavailable`; a hand edit to the code side reading
stale on both ends; a prompt edit reading stale on both ends; a referential
lie still rejected as `invalid-candidate`; existing entries unaffected.

Gate: the amendment regenerated through `add` / `commit`, full battery green,
and the query layer serving direction, provenance, and both-ends staleness.

Cost class: one regen agent.

## Phase 2: the capture verbs, and the reads they stand on

Goal: `napl edit` and `napl write` exist, fully deterministic, feeding the
guarded store.

Step 2a, the reads the verbs need, folded from the gaps note and only these:

- GG1, working-tree read mode: `napl q` / `napl prompt` gain a mode that
  enumerates and renders the pending working-tree prompt, sections and
  `::: test` cases included, so a tool amending a prompt can read exactly
  what it is amending without a raw file read.
- G3, byte-exact span retrieval: a retrieval mode keyed by section or line
  range returning the exact source bytes, so a splice is deterministic.
- G8, pre-add validation: dry validation of an edited prompt, frontmatter,
  directive grammar, and reference ranges, before anything stages.

Step 2b, the verbs. `napl edit` / `napl write` carry the Claude Code
Edit/Write signatures plus an optional reference argument and an optional
provenance envelope. Either side is editable: markdown or src, by human or
LLM. Per call, deterministically:

- apply the edit to the working tree;
- when a reference is supplied, in either direction, validate it
  referentially (the line exists, the path is inside the right placement),
  record the entry with its direction and provenance per Phase 1, and stage
  it through `add`, the same staged-record path everything else uses;
- mark every existing reference whose endpoint the edit touched stale, on
  both ends, and never repair any of them;
- refuse deterministically when the reference names a nonexistent line, a
  path outside placement, or when the edited prompt fails the G8 validation.
  Refusals are new terminal outcomes with pinned exit codes under a contract
  bump; none reuses `mapping-integrity`.

What the verbs never do: synthesize or rewrite prose, invoke a model, decide
placement, repair a reference, or bypass the guard. `napl add` and
`napl commit` remain exactly what they are; the verbs are a lighter capture
layer in front of the same door. Reference entries are an order-independent
set; recording order never enters identity.

Deliverables: two amendments (reads, then verbs), each with `::: test` cases
pinning at least: working-tree enumeration sees an uncommitted section;
byte-exact retrieval round-trips; an edit with a valid code-to-prompt
reference stages and commits; the same call twice produces byte-identical
records; a reference to a missing line refuses with its named outcome; an
edit to a referenced line marks the reference stale on both ends; a
prose-only edit needs no reference.

Gate: an end-to-end walkthrough, one real edit taken from call to committed
store purely through the verbs, plus the refusal and determinism tests green.

Cost class: two regen agents.

## Phase 3: diagnostics publication

Goal: the squiggly. The LSP publishes diagnostics derived from staleness
facts, on both ends of every stale reference: the sentence whose code moved
and the code whose sentence changed. Sync debt becomes visible where you
edit, like type errors for documentation.

Rules, carrying the server's existing character:

- publication is a pure derivation from records plus the working tree, no
  background mutation, no clocks, no scanning loops beyond what the editor
  protocol requires;
- hover states exactly what is known and nothing more: recorded at edit time
  by model X (or `unavailable`), referentially valid, fresh or stale, which
  end drifted. No wording implies verified semantics;
- missing or unparseable records degrade to no diagnostics, never an error;
  a stale mapping keeps being served marked stale everywhere else it already
  is;
- resolving a diagnostic is a human or LLM re-affirming or re-pointing the
  reference through the Phase 2 verbs. The server proposes nothing.

Deliverables: one amendment to the lsp portion of the porcelain section with
`::: test` cases pinning: a stale reference publishes on both endpoints; a
fresh one publishes nothing; hover wording carries provenance and freshness
and nothing semantic; absent records publish nothing and answer empty.

Gate: both-ends publication observed in the vscode extension against a real
drifted module, and the degrade tests green.

Cost class: one regen agent.

## Phase 4: pricing edits

Goal: `napl cost` prices edits the way it prices generations. Edit provenance
envelopes validate through the existing evidence registry, attach to the
staged records the verbs produce, and enter the cost calculation over the
same pinned pricing-table provenance. Unknown models price as unknown, absent
envelopes as `unavailable`, never zero.

Deliverables: one amendment with `::: test` cases pinning: a cost report over
a receipt set containing verb-staged records includes the edits; an edit
without an envelope reads `unavailable`; an unknown model reads unknown;
byte-identical reports across runs.

Gate: full battery green. After this phase the pivoted product is complete:
capture, references, both-ends staleness, the squiggly, honest hover, and
priced provenance, all deterministic.

Cost class: one regen agent.

## Phase 5: the lint tier

Goal: everything semantic from the old Phases 1 through 3, re-homed as opt-in
lint. Advisory, never a gate, never a refusal on the write path, price quoted
before anything runs. An LLM or human runs it when they want the trust
upgrade. The three drafts are the specification of record for these checks;
this phase re-scopes their refusal semantics to findings.

The checks:

- witness check, the cheap trust upgrade: a referenced edit has a test that
  fails before and passes after, established by execution per the
  oracle-integrity rules (fails-before means the assertion itself on a loaded
  artifact; a pre-passing or erroring witness is not differential).
  Deterministic, no generation spent.
- contradiction screen, two layers per the conflict-capture protocol: layer A
  deterministic witness disagreement, complete within its definition; layer B
  an advisory LLM screen, k independent blind samples, any flag reports,
  label-only signal, k defaulting conservatively to 3 PENDING-S12. Findings
  name both sentences; dismissals are recorded and not re-flagged.
- capture-quality checks PENDING-S13, conservative defaults until the numbers
  land: condition preservation (a condition stated in the message or
  exercised by a distinguishing witness survives verbatim), removal-as-
  deletion (a removal that landed as an added negation flags), single-source
  placement (a non-idempotent rule relevant to two sections placed twice
  flags).

Every finding is a diagnostic with the same honest vocabulary as hover, and
every run reports its price through the Phase 4 seam. The protocol's two
admitted incompletenesses stand: contradictions neither layer catches on
untested behavior ship silently, and misclassified idempotence is caught only
if a test observes double application.

Deliverables: a re-scoped protocol note recording the gate-to-lint re-homing
(free doc work), then one amendment adding the lint commands with `::: test`
cases pinning: advisory-never-blocking, price reported before sampling,
dismissal persistence, layer A determinism.

Gate: lint runs end to end on a real module with its price visible; S12 and
S13 remain open refinements of k and cadence, not blockers, per the accepted
protocol.

Cost class: free doc work plus one regen agent to build; per run, executed
tests for free checks and k model samples (default 3) per screened pair.

## Phase 6: the causal audit, optional and last

Goal: the S11 remove-and-regenerate check as the on-demand gold stamp. Run
per claim, on demand, its cost quoted first: about ten generations per claim
(two arms of n=5), fully parallelizable, priced through the Phase 4 seam.
Parameters as decided after S11: n=5, k=3 strict majority, region-scoped
geometry, layer 0 witness-on-artifact as a free precondition, four verdict
states (supported, refuted-no-causality, refuted-wrong-span,
under-determined). Verdicts are compiler-computed only, recorded with full
provenance (model, prompt slice hash, test-set hash, n, k, geometry metric,
raw counts, usage), and currency (current, prior-oracle, prior-model) is
computed at read time, never stored, per the oracle-integrity draft. A
supported verdict upgrades a reference's served grade; a refuted one flags;
nothing on the write path ever waits for any of it.

The gating probe, and whose gate it is: S11 was exact at n=5 k=3 on a
seven-line toy, with the region-scoped metric designed after seeing the
samples and the prompt-injection adversary untested. The unresolved scale
question is whether ablation discriminates on a 600-line prompt, where the
claimed span is one of forty, cross-talk rises with prompt density, and
guard-versus-value is too crude a region split. Before this phase builds
anything, a probe battery re-runs the S11 protocol on a real-scale module,
including an injection stimulus and a whole-file-span stimulus. The probe
gates this phase only. If discrimination does not hold at scale, the audit
tier stays unbuilt or stays bounded to small modules, and the product from
Phases 1 through 5 is untouched, because nothing in it ever depended on
ablation.

Deliverables: the scale-probe report, then, if the probe passes, one
amendment adding the audit command over the drafts' semantics.

Gate: the probe report reviewed by the user, with the go or no-go decision
recorded in it.

Cost class: the probe is on the order of a hundred generations (ten claims at
ten generations each); the build is one regen agent; each audited claim
thereafter is about ten generations, quoted before running.

## Traceability: every old requirement and risk, re-homed

Nothing from the old plan is silently dropped. Requirements 1 through 12 and
the two risks map as follows.

| Item | Old home | New home | Disposition |
| --- | --- | --- | --- |
| 1 contradiction detection (S7, E1) | Phase 3 gate, hard refusal | Lint tier (Phase 5), two-layer screen | Re-homed. No model merges prose on the write path, so there is no in-loop resolution to forbid; detected conflicts surface as findings, never silently resolve |
| 2 reconciliation surfacing (S9) | Phase 3 gate, blocking diff confirmation | Retired | The mechanism it guarded, model-mediated synthesis rewriting existing prose, does not exist on the write path. Humans and LLMs edit prose directly; conflicting prose surfaces via staleness diagnostics and the contradiction screen |
| 3 removal needs current spec (F1) | Phase 3 rule, describer context | Retired, with GG1 carried | There is no describer to feed. The working-tree read mode the rule depended on survives as a Phase 2 prerequisite; the removal-as-negation heuristic survives as a Phase 5 capture-quality check |
| 4 universality-constrained capture (E3, F4B) | Phase 3 describer instruction | Lint tier (Phase 5), capture quality, PENDING-S13 | Re-homed. No describer runs at edit time; the constrained-capture discipline becomes an advisory check on LLM-authored sentences |
| 5 test-pass verdict, coverage load-bearing (S6, F2, F4A) | Phase 2, enforced at edit time | Lint tier (Phase 5) witness check; ledger | Re-homed. The witness discipline is the cheap opt-in trust upgrade; unwitnessed behavior stays unprotected by design and the ledger says so |
| 6 single-source placement (E2, S10) | Phase 3 rule, enforced Phase 5 | Lint tier (Phase 5), capture quality | Re-homed as an advisory check with the same conservative default and the same admitted idempotence gap |
| 7 round-trip is not attribution (Codex 1, 3) | Phase 1, the reason the old plan existed | Audit tier (Phase 6) plus the write path's vocabulary | Re-homed twice: the causal check that answers it becomes the optional gold stamp, and the write path stops claiming what it cannot check, hover says claim-with-provenance, nothing more |
| 8 differential witness (Codex 1) | Phase 2, refusal at edit time | Lint tier (Phase 5) witness check | Re-homed from gate to opt-in, execution-verified semantics unchanged per the oracle-integrity draft |
| 9 provenance invariants, atomic recovery (Codex 3) | Phase 4 store model | Write path (Phases 1, 2) | Kept. References are an order-independent set, staging rides the existing journaled add/commit atomicity, supersession and retirement are explicit states, order never enters identity |
| 10 oracle immutability (Codex 6) | Phase 2, enforced Phase 4 | Lint and audit tiers (Phases 5, 6) | Re-homed. Nothing on the write path regenerates, so there is no in-loop verdict to capture; when lint or audit runs, the frozen-oracle, content-hash-bound witness, and confirmed-oracle-change rules of the draft bind those runs |
| 11 contradiction detection is flaky (Codex 2, Fable 2) | Phase 3 protocol shape | Lint tier (Phase 5), layer B advisory, k PENDING-S12 | Re-homed with the flakiness downgraded from gate-critical to advisory noise; a false positive costs a dismissal, not an interrupted loop |
| 12 universality can corrupt conditionals (Fable 6) | Phase 3 corrected instruction | Lint tier (Phase 5), condition preservation, PENDING-S13 | Re-homed with the verbatim-preservation rule and the S13 probe intact |
| Risk: model-version drift (Fable 7) | Workstream WS-D across phases | Dissolved on the write path; audit-tier currency (Phase 6) | Recorded provenance is a historical fact no model upgrade can invalidate. Where verdicts exist at all (Phase 6), currency is computed at read time and prior-model is its own state, never green, never red |
| Risk: oracle capture (Codex 6) | Workstream WS-O across phases | Audit tier (Phase 6), surface shrunk | The capture surface shrinks to the runs that actually judge something; the draft's rules 1 through 4 bind them, and the residual hole (a human confirming a bad oracle change) stays surfaced, not prevented |

## The honest-limits ledger

A standing section, carried into the final feature doc, listing what each
tier does and does not guarantee. Every entry names the phase that accepted
it.

The write path (Phases 1 through 4) guarantees: the reference's endpoints
existed at record time, the path sat inside the right placement, the
provenance is compiler-recorded and authentic, staleness honestly reports
every change to either end, and hover never says more than that. It does not
guarantee: that the sentence describes the code, that a fresh reference is a
true one (fresh means unchanged since claimed, never true), that any behavior
is covered, or that a hand edit preserved meaning. A model or human can
record a wrong reference and, until someone runs lint or a reader notices,
hover presents it, marked only with what is actually known. Accepted by the
pivot; owned by Phase 1.

The lint tier (Phase 5) guarantees, per run and at check time: an executed
fails-before passes-after witness where the check passes; no detected
conflict silently resolving; layer A completeness within its deterministic
definition. It does not guarantee: detection itself (a contradiction below
both layers, on untested behavior, ships silently), layer B reliability
(advisory, flaky, k pending S12), capture-quality completeness (heuristics,
rates pending S13), or that a passing check remains meaningful after the next
edit. Accepted with the protocol on 2026-07-29; owned by Phase 5.

The audit tier (Phase 6) guarantees, per supported verdict: causal necessity
of the sentence for the witnessed behavior under the recorded model, n, k,
and geometry, localized to the claimed span up to test equivalence, with the
verdict's conditions recorded and its currency computed honestly. It does not
guarantee: that the sentence describes everything in the span, anything about
untested behavior, stability under other models or versions, or
discrimination at scale until the 600-line probe answers. Carried S11
caveats: the region-scoped metric was not held out, three true claims bound
false-reject weakly, one model filled every role, and the prompt-injection
adversary is untested until the probe includes it. Owned by Phase 6.

Global, from the pivot itself: with no single source of truth, both sides can
be edited into contradiction simultaneously and legally. The system shows the
drift on both ends and never resolves it; resolution is always a human or LLM
act through the tools. Honesty over guarantee, visibility over enforcement.

## Sequencing summary

Phase 1 first because everything serves or reads the reference record. Phase
2 next because the verbs are the only new writer and they need the record and
the three reads gaps. Phase 3 next because the squiggly is the product and it
only needs staleness facts that exist after Phase 1. Phase 4 completes the
product with pricing. Each of the four is independently shippable; the
product is usable after any prefix of them, and complete after Phase 4.
Phase 5 ships separately whenever wanted, its S12 and S13 parameters
refining conservative defaults rather than blocking. Phase 6 is optional,
gated by its own scale probe, and nothing before it depends on its outcome.
Fable authors every amendment; opus regenerates every module through the
guarded path; no phase hand-edits generated source or `.napl/` records.
