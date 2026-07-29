# Plan: generated tests, the oracle as a generated first-class output

Date: 2026-07-29
Status: THE PLAN for the generated-tests workstream. Supersedes
`2026-07-29-generated-tests-spec.md` in full; the draft's problem statement,
frozen-oracle rule, and API-driven workflow are carried forward accepted, and
everything else is restated here under the adversarial review by codex
(gpt-5.6-sol, nine findings, four HIGH and five MEDIUM, plus answers to the
draft's three open questions), every finding resolved below as a design
decision rather than a caveat. This workstream is gated by the
references-first plan's Phase 2b landing: nothing here starts, and no
amendment here is authored against the store, until the capture-verbs
amendment (contract 4, currently pending with its regen queued) is committed
and green. This plan touches none of the references-first phases and changes
nothing they own.

## What carries forward from the draft, verbatim in force

The problem. Live tests under `crates/<crate>/tests/` are a hand-maintained
seam outside every module's owned globs, and the seam costs three things the
language claims to care about: no linkage (nothing verifies every `::: test`
case has a live test proving it), no attribution (the code that certifies
everything has no prompt mapping, no staleness, no hover, no blame), and a
false provenance story (the same agent class that generates code hand-writes
the tests, so hand maintenance buys no trust that generation would lose).

The rule that must survive. Frozen oracle per transition: the candidate tree
of a code regeneration must not contain, and its transition must not
install, any path under the test ownership of the module being regenerated.
Green certifies the candidate against tests it could not touch.

The workflow. Test generation is API-driven end to end: the agent discovers
work from the status surface, reads each case as structured data from
`napl q` (`{name, given, expect, lines}`, committed or working tree), reads
the recorded public surface from the store, authors one test function per
case, emits the attribution map as a mechanical join over API-supplied data,
and lands through `napl check`, `add`, `commit`. No raw file reads, no
model-invented line ranges.

## What the review changed

The draft claimed the separate slice makes silent oracle drift cease to
exist as a category. The review showed that claim proves only same-transition
path disjointness: a surface change re-keys the test slice, the same agent
class regenerates, and weakened assertions arrive frozen for the next code
transition — captured with provenance, not prevented. The draft's work API
reported surface-stale slices as current, its wave ordering deadlocked on
breaking surface changes, its migration story assumed a one-to-one shape the
legacy corpus is not known to have, its identity design conflated oracle
identity with compile compatibility, and its ownership grammar froze the
top-level `.rs` files while leaving fixtures, snapshots, and shared helpers
outside the oracle. Each of these is closed by construction in the phases
below; the traceability table at the end maps every finding to its resolving
phase.

## Standing rules for every phase

- `.napl` prompts are Fable-authored source; `.napl/` records are generated
  state changed only through `add` / `commit`. Every regeneration is
  performed by an opus agent through the guarded path. No phase hand-edits
  generated source or `.napl/` records.
- Every new refusal or outcome joins the closed terminal-outcome table with
  a pinned exit code and rides a CONTRACT_VERSION bump. `mapping-integrity`
  is never reused for a new meaning. Phase 1's outcomes ride the first bump
  after the pending contract 4 lands.
- Every phase ships with `::: test` cases in the amendment, pinning the new
  behavior before the regeneration runs.
- Absent telemetry and absent audit facts read `unavailable`, never zero and
  never current. Staleness is observational; nothing here repairs anything
  automatically.
- Linkage claims are always worded as structural linkage completeness, never
  coverage. The witness check stays advisory, exactly as the
  references-first plan's Phase 5 defines it, and no wording in any
  amendment of this workstream implies otherwise.

## Phase 1: the ownership and identity amendment

Goal: the `napl.napl` amendment that fixes what a test slice is, what it
owns, what its identities are, and what a re-key authorizes. This phase is
the load-bearing one; every later phase reads its records.

Ownership (closes F9, and open question 1 per the review's answer). One test
slice per module: module M with target rust gains a derived slice `M/tests`
owning `crates/<crate>/tests/<module>_*.rs`. Additionally one crate-level
shared support slice per crate, explicitly owned, covering the complete
transitive test artifact that is not per-module: `tests/common/`, fixtures,
snapshots, data files, and harness configuration that tests read. The
support slice is generated and attributed like any other slice, with
law-style entries where no single case maps; it participates in the frozen
oracle: a code candidate touching either the module's test glob or the
support slice's globs is `invalid-candidate`. Freezing only top-level `.rs`
paths is rejected as insufficient — the oracle is the complete transitive
test artifact, and everything a test reads at run time is inside some owned
slice or it is a compile-time rejection for the test candidate that reads
it. Owned globs remain disjoint by the existing commit invariant. Per-crate
test slices are rejected: they couple unrelated cases, broaden re-keying,
and let one module's surface change authorize rewriting another module's
tests.

Identity (closes F5 and F6). The single inputKey conflated oracle identity
with compile compatibility, so a harmless public API addition authorized
unrestricted oracle regeneration. The test slice instead carries four keys:

- `caseKey`: the semantic case manifest plus the test-generation contract.
  Case identity within it is module id plus normalized case name; the
  semantic hash per case is over canonical `{given, expect}` (the exact
  value grammar already maps 1:1 onto canonical JSON, so canonicalization
  is free); the manifest is a canonical map keyed by case identity, not an
  ordered list, because case order is not semantic.
- `surfaceKey`: the module's recorded public surface hash, compile
  compatibility only.
- `attributionKey`: the location hash — exact prompt source spans of the
  cases. Kept separate so a pure line move (prose inserted above a case)
  refreshes attribution without re-keying the oracle or authorizing any
  behavior rewrite.
- `testOutputKey`: the generated output identity, the analogue of
  baseStateKey for the slice's own committed bytes.

Permitted transitions are defined by which key moved, and that table is the
contract. `attributionKey` alone: attribution refresh, byte-identical test
output required. `surfaceKey` alone: the adaptation class only, defined
next. `caseKey` moved: full regeneration of the affected cases' tests, the
ordinary oracle change, Fable-authored and visible in the prompt diff.
Contract version moved: full regeneration under the new contract.

The adaptation class and the oracle fingerprint (closes F1). A surface-only
re-key authorizes exactly three kinds of edit: import paths, renamed public
symbols, and harness wiring. It never authorizes a semantic assertion
change. Enforcement is not discipline but a stored fact: at every test-slice
commit the compiler records a per-case oracle fingerprint — a hash over the
test function body with the permitted adaptation regions (use declarations,
resolved symbol tokens drawn from the surface delta, harness preamble)
excluded from the hashed content. On a commit whose `caseKey` is unmoved,
the recomputed fingerprint must equal the stored one per case; a mismatch is
a new terminal outcome, `oracle-drift`, pinned exit code, joining the closed
table under this phase's CONTRACT_VERSION bump. The only path past
`oracle-drift` is explicit human sanction: a flag on `add` that records the
sanction, the sanctioning identity, and the per-case fingerprint delta in
the transition's provenance, served on hover and query. Sanction is a
recorded human act, never an agent default; the residual hole — a human
sanctioning a bad change — is carried in the ledger, surfaced, not
prevented.

Breaking surface changes (closes F2). The draft's "code first, tests after"
deadlocks: after a breaking surface change the committed tests no longer
compile, so the code candidate cannot go green; tests regenerated first
against the proposed surface do not compile against installed code. The
protocol is expand/migrate/contract, and it is the only protocol: land a
backward-compatible expanded surface judged green against the old oracle;
land the case edits and regenerated tests against the expanded surface;
land the implementation change; contract the old surface only when no
committed test consumes it, which the compiler can check because test
slices record the surface they compiled against. Intentionally atomic
breaking changes are rejected as unsupported. The alternative — a paired
code-plus-tests transition judged against the old oracle with the test side
independently validated before an atomic install — is rejected because the
guarded commit has no multi-slice transaction class today, adding one is a
new machinery class with its own conflict semantics, and every breaking
change expressible at all is expressible as an expand/migrate/contract
sequence of ordinary green single-slice transitions. The cost of the
rejection is a temporarily widened surface, which is cheap, visible, and
already how the workspace's own contract bumps behave.

Deliverables: one amendment with `::: test` cases pinning at least:

- name: a code candidate touching an owned test path is invalid-candidate
- name: a code candidate touching the shared test-support slice is
  invalid-candidate
- name: a code-only regeneration leaves every test byte identical
- name: a surface-only re-key with an unmoved caseKey permits only the
  adaptation class
- name: an assertion-body change under an unmoved caseKey is refused as
  oracle-drift
- name: a sanctioned oracle-drift commit records the sanction in provenance
- name: a pure line move refreshes attributionKey and leaves caseKey and
  every oracle fingerprint unmoved
- name: the per-case oracle fingerprint survives a surface adaptation
  byte-for-byte
- name: a contracted surface still consumed by a committed test is refused

Gate: the amendment regenerated through `add` / `commit`, full battery
green, the four keys and the fingerprint served from the query layer.

Cost class: one regen agent, plus the amendment itself as Fable doc work.

## Phase 2: the work API and the status row

Goal: the status surface tells the truth about test-slice staleness, in
kinds, and the test slice is addressable.

The draft's work list was linkage findings alone, and an empty list meant
current — which reported a surface-stale slice as done. The work API instead
distinguishes six staleness kinds, each a distinct machine-readable fact:
missing linkage (case with no attributed test), orphaned linkage (test
attributed to no live case), case-content stale (`caseKey` moved),
attribution-location stale (`attributionKey` moved), surface-compatibility
stale (`surfaceKey` moved), and contract-version stale. A non-current key
produces work even when linkage cardinality is perfect; empty linkage
findings never imply current, and the API's "current" verdict is defined as
all four keys reproducing plus zero linkage findings, nothing weaker. Each
kind names its permitted remediation from Phase 1's transition table, so the
regenerating agent learns not just that there is work but what class of
edit the work authorizes.

The status row (closes open question 3 per the review's answer). The test
slice is its own status row, addressable as `M/tests`, grouped visually
beneath the module's row. It has independent ownership, identities, outputs,
freshness, and history; a single module freshness value cannot honestly
render "code fresh, tests surface-stale, attribution location-stale."
Commands target `M/tests` directly wherever they target modules.

The oracle-advanced fact (closes open question 2 per the review's answer).
The case manifest hash does not ride the code slice's inputKey. Putting it
there creates an operational cycle and forces code regeneration for
editorial case changes. Instead the store records an explicit
oracle-advanced fact on the module's code row whenever the test slice
commits under a moved `caseKey` after the code slice's last transition: the
code is current by its own inputKey but the oracle that would judge its next
transition has moved. The fact is observational, surfaced in status and
hover, and clears on the next code transition. The deliberate two-step of a
behavior change stays deliberate and stays visible without contaminating
code identity.

Deliverables: one amendment with `::: test` cases pinning at least:

- name: a surface change with perfect linkage reports surface-compatibility
  stale, never current
- name: each of the six staleness kinds is reported as its own named fact
- name: the test slice appears as its own status row addressable as M/tests
- name: a case edit after a code commit records an oracle-advanced fact on
  the code row
- name: an oracle-advanced fact clears on the next code transition
- name: empty linkage findings with a moved surfaceKey is work, kind named

Gate: full battery green; the six kinds and the oracle-advanced fact
observed end to end on a real module driven stale each way.

Cost class: one regen agent.

## Phase 3: bootstrap cross-checks

Goal: before migration certifies anything, the machinery that will certify
it is itself checked by something it does not implement. Case enumeration,
linkage findings, and line-range serving are all NAPL-generated code; a bug
in the enumerator can omit a case, make linkage report zero findings, and
let migration certify completeness with the faulty enumerator as its own
judge. That is a trust bootstrap, not a hash circularity, and it needs an
independent leg.

The cross-check battery, built in the conformance runner's hand seam (the
runner is already the acknowledged hand-constructed harness, so this adds
no new seam): an independent byte-level case enumerator — a deliberately
separate implementation over raw prompt bytes, sharing no code with the
query path — whose per-module case count and canonical manifest are
compared against `napl q`'s answers across every module in the workspace;
mutation fixtures proving the comparison has teeth, one mutant that omits a
case and one that duplicates a case, each detected by the cross-check; and
a golden list of expected case identities per module, committed as fixture
data independent of any generated output, that both enumerators must
reproduce.

Deliverables: the cross-check harness and fixtures, plus `::: test` cases
pinning at least:

- name: independent byte enumeration and the query API agree on case count
  and canonical manifest for every module
- name: an enumerator mutant omitting a case is detected
- name: an enumerator mutant duplicating a case is detected
- name: the golden case-identity list reproduces from both enumerators

Gate: the cross-check green over the entire workspace. No migration step in
Phase 4 runs before this gate holds, and the cross-check remains in the
battery permanently, not scaffolding.

Cost class: probe plus harness work in the conformance runner; no regen
agent (the harness is hand-seam property).

## Phase 4: the audited migration, module by module

Goal: the legacy corpus moves into test-slice ownership honestly. The
draft's claim — adoption file by file, nothing rewritten, always green,
exactly one function per case — is dropped: the legacy corpus is not known
to have that shape, and an attribution map written over a many-to-many
reality is dishonest.

The pre-migration audit comes first, and ownership changes never precede
honest attribution. For each crate, an audit pass classifies every existing
test function and every existing case into exactly one of six classes:
adopt one-to-one (function matches case, attribution written as-is); split
required (one function covers several cases; rewritten as one function per
case, judged green before and after); merge required (several functions
jointly establish one case; consolidated the same way); legacy-law
retention (a test asserting behavior no case states; retained under the
support or module slice with a law-style file-less attribution entry,
flagged as law in the query layer); generate-missing (a case with no test;
a test is generated for it — this is new authorship, named as such, not
adoption); orphan exemption (a test that should not map to any case and is
not law; either a new case is authored for it or an explicit recorded
exemption retires it). The audit report is a committed document per crate,
listing every function with its class, and it is the migration's work
order.

Migration then proceeds module by module, one at a time, each step a
guarded test-slice commit with its attribution map and its oracle
fingerprints recorded at adoption, full battery green before and after
every step. Green is necessary, never sufficient: the audit classification
plus the Phase 3 cross-check are what certify attribution honesty, and the
plan says so. The napl-store crate's ported tests stay outside as ported
legacy property, the one remaining hand seam, stated as such.

Deliverables: the per-crate audit reports (doc work), then per-module
migration commits, with `::: test` cases pinning at least:

- name: every case in a migrated module has an attributed test and linkage
  findings are zero
- name: a migrated legacy-law test serves flagged as law
- name: a recorded orphan exemption is served and never reported as
  orphaned linkage
- name: migration of one module leaves every other test slice's keys
  unmoved

Gate, per module: battery green before and after, cross-check green, audit
classes fully discharged for that module. Gate, overall: every module
migrated or explicitly exempted, workspace linkage findings zero.

Cost class: doc work for the audits, then one regen agent per module,
sequenced strictly one module at a time.

## Phase 5: the linkage lint

Goal: the structural check, honestly worded, in the lint tier. The check is
a pure read over two attribution maps: every case has exactly one attributed
test function, no test is attributed to a dead case. Its name and its
output vocabulary are structural linkage completeness; nothing in the
lint's wording, hover text, or documentation calls it coverage, because a
generated function can be vacuous, ignored, or weaker than its case while
cardinality holds. The witness check — a test that fails before and passes
after — remains advisory, priced, and opt-in, exactly where the
references-first plan's Phase 5 put it; this plan neither promotes it to a
gate nor duplicates it, and adopting a generated oracle does not require
it. What closes here is the linkage gap from the problem statement, and
only that.

Deliverables: one amendment with `::: test` cases pinning at least:

- name: a case with no attributed test is a linkage finding
- name: a test attributed to no live case is a linkage finding
- name: linkage output is worded as structural completeness, never coverage
- name: the linkage check is advisory and blocks nothing on the write path

Gate: lint runs end to end over the migrated workspace with zero findings,
and a deliberately broken fixture module reports both finding kinds.

Cost class: one regen agent.

## Traceability: every codex finding, resolved

| Finding | Severity | Resolution | Phase |
| --- | --- | --- | --- |
| F1 files frozen, not meaning | HIGH | Adaptation class (imports, renamed symbols, harness wiring) is the only authority a surface-only re-key grants; per-case oracle fingerprint excluding adaptation regions, stored and compared at commit; mismatch is `oracle-drift`, terminal, pinned exit code; only explicit recorded human sanction passes it | Phase 1 |
| F2 wave-ordering deadlock | HIGH | Expand/migrate/contract is the only breaking-change protocol; intentionally atomic breaking changes rejected as unsupported, with the paired-transition alternative rejected as a new multi-slice transaction class the commit machinery does not have and does not need | Phase 1 |
| F3 surface-stale reads as current | HIGH | Work API distinguishes six staleness kinds; current means all four keys reproduce plus zero linkage findings; empty linkage never implies current | Phase 2 |
| F4 migration cannot be adoption-only | HIGH | Six-class audited classification with a committed pre-migration audit per crate; ownership never precedes honest attribution; green necessary never sufficient | Phase 4 |
| F5 inputKey conflates oracle and compatibility | MEDIUM | Four keys — caseKey, surfaceKey, attributionKey, testOutputKey — with permitted transitions defined by which key moved | Phase 1 |
| F6 case-manifest hash underspecified | MEDIUM | Case identity is module id plus normalized case name; semantic hash over canonical given/expect; location hash separate under attributionKey; manifest is a canonical map, not ordered; a line move refreshes attribution only | Phase 1 |
| F7 cardinality is not coverage | MEDIUM | All linkage claims worded as structural linkage completeness; witness check stays advisory per the references-first plan, stated in the amendment's own vocabulary | Phase 5 |
| F8 bootstrap trust gap | MEDIUM | Independent byte-level enumerator in the conformance hand seam, compared against the query API workspace-wide; mutation fixtures prove omission and duplication are detected; golden case-identity fixtures; gate precedes all migration | Phase 3 |
| F9 shared test infrastructure outside the oracle | MEDIUM | Crate-level shared support slice owns tests/common, fixtures, snapshots, data, harness config; the complete transitive test artifact is oracle; code candidates touching it are invalid-candidate | Phase 1 |

Open questions closed per the review's answers: per-module test slices plus
one crate-level support slice (question 1, Phase 1); the case manifest hash
does not ride the code inputKey, an explicit oracle-advanced status fact
carries the deliberate two-step instead (question 2, Phase 2); the test
slice is its own status row addressable as `M/tests` (question 3, Phase 2).

## The honest-limits ledger

What this design still does not guarantee, each entry owned by the phase
that accepted it.

A generated assertion can be weaker than its case intends. Generation
inherits this from the model class that already hand-writes tests today; it
does not create it. The oracle fingerprint freezes assertions between case
edits; it says nothing about whether the assertion was strong when first
generated. Case review remains human; the witness check remains the opt-in
upgrade. Accepted by the carried draft; owned by Phase 1.

The witness check is advisory. Structural linkage completeness is the only
enforced claim; a vacuous, ignored, or under-asserting test passes linkage.
Anyone wanting execution-verified semantics runs the lint tier's witness
check and pays its price. Owned by Phase 5.

The human-sanction hole in F1 stands. `oracle-drift` stops the agent; it
does not stop a human sanctioning a bad assertion change. The sanction is
recorded, attributed, and served, so the act is auditable — surfaced, never
prevented. Owned by Phase 1.

Expand/migrate/contract leaves a widened surface installed between expand
and contract, and the contract step depends on someone finishing the
sequence; an abandoned migration leaves the old surface live and consumed.
Status shows the unconsumed-surface diagnosis; nothing forces completion.
Owned by Phase 1.

The adaptation-region exclusion in the fingerprint is a syntactic
definition; a sufficiently perverse renaming could smuggle semantics
through a symbol rename. The regions are pinned narrowly (use declarations,
surface-delta symbol tokens, harness preamble) and any widening of the
definition is itself a contract change. Owned by Phase 1.

The Phase 3 cross-check certifies enumeration and linkage bookkeeping at
migration time and continuously thereafter; it does not certify the
semantic content of any test. The napl-store ported tests remain outside
the system entirely, the one hand seam, stated as such. Owned by Phases 3
and 4.

## Sequencing summary

Nothing starts until the references-first plan's Phase 2b lands with
contract 4 committed; this plan's Phase 1 rides the next CONTRACT_VERSION
bump after it. Phase 1 first because ownership, the four keys, the
adaptation class, the fingerprint, and the breaking-change protocol are the
records everything else reads. Phase 2 next because the work API and the
`M/tests` row are how any agent discovers work at all, and the
oracle-advanced fact must exist before the first real case edit lands under
the new regime. Phase 3 before any migration because the machinery that
certifies migration must first be certified by an independent leg. Phase 4
is the long middle, one module at a time, audit before ownership, green and
cross-checked at every step. Phase 5 last because the lint is a pure read
over records that only exist in full once migration completes, and it ships
the closing claim of the workstream: zero linkage findings, honestly
worded. Fable authors every amendment and audit document; opus agents
regenerate every slice through the guarded path; no phase hand-edits
generated source or `.napl/` records.
