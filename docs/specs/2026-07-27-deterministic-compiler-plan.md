# Deterministic compiler plan, rev 4

Date: 2026-07-28. Status: governing spec. Rev 3 merged five adversarial
reviews of rev 2 (codex rev-1 and rev-2 passes, two independent opus reviews,
the coordinator's own pass) and the Unison prior-art study, under maintainer
rulings recorded inline. The largest correction over rev 2 is honesty about
inheritance: rev 2 presented several properties as already implemented by the
store machinery when they are new work. Rev 3 marks every such property NEW
and gates it. Rev 4 folds the codex rev-3 review (12 findings, all verified
and accepted; the response log lives in docs/specs/reviews/): the three-part
footprint model, the surface bootstrap slice, target identity in inputKey,
the two-family commit outcome taxonomy, re-exports recorded as written, the
normative operation-footprint table, the funded standard slice, the
falsifiable target extension contract, the staged read-side guarantee,
cross-revision contractVersion enforcement, bounded evidence ingestion, and
the expanded gate battery.

## The two principles

**P1, ownership.** The language owns the `.napl` source, the derived machine
layer, the store, and the mappings between them: prompt-to-output attribution,
drift, blame, line ancestry, file ownership, recorded public surfaces,
history, and concurrency-safe state transitions. Every owned fact is provable
from content alone. Everything else — invoking models, writing generated code,
building, testing, linting target code, scheduling, pricing — is outside the
language. The language records external facts as evidence when presented; it
never produces, requires, or enforces them.

**P2, footprint scoping.** Every operation declares an explicit, minimal
footprint over content identities, in three parts:

- its **read set**: the content identities it consumed (its own source hash,
  its direct dependencies' recorded surface hashes, its placement facts, the
  target-definition hash, the contract version, its owned-output base),
- its **semantic write set**: the owned records it changes (module state,
  surface records, ownership and placement facts, member-set deltas),
- its **derived projections and physical install paths**: shared views
  recomputed from the merged head (the crate manifest, member lists) and the
  owned output paths it materializes. Declared, but projection overlap is
  never conflict-bearing.

Two operations conflict when their semantic write sets overlap, or when one's
accepted write changes a content identity in the other's read set. Overlap on
a derived projection is not a conflict: the projection is recomputed exactly
once from the winning merged head inside commit and rebase, so any landing
order yields the same installed bytes for the same member set (gate 22 asserts
both the semantic commutativity and the installed-manifest correctness).
Overlap on owned physical output paths implies an ownership violation and is
rejected. Shared read-only facts (a common dependency surface, the contract
version) never conflict. Reads of identical identities are always safe. This
replaces rev 2's "closures intersect" axiom, which wrongly made all operations
conflict through shared read facts, and closes rev 3's residual contradiction
where shared aggregates physically collided with the write-set rule.

Everything below derives from P1 and P2. When a future question is not covered
here, deriving the answer from P1 and P2 is the specified procedure.

## Identity vocabulary

Defined once, used everywhere (all serialization canonical per the
determinism contract; hash algorithm and per-kind domain separators are pinned
in S1):

- **contractVersion**: the manual identity discriminator for the compiler's
  semantic behavior. It is a declared version constant covering: the canonical
  serialization rules, the hash algorithm and domain separators, the closure
  manifest schema, the rules for interpreting target definitions, and every
  target-neutral compiler rule that affects output bytes (per-target grammars
  and extractors are discriminated by their own target-definition hash, not by
  contractVersion). Any change to any of those bumps
  it; a release whose semantic output differs in any byte without a bump is a
  defect class of its own (gate 4). It is Unison's `unique` discriminator
  lesson applied ahead of need: structural identity alone is never quite
  enough, and the discriminator must exist from day one.
- **surfaceHash** (per module, per target): hash of the module's recorded
  public surface — extracted from committed generated output at commit time
  (maintainer ruling below).
- **inputKey** (per module, per target): `H(canonical closure manifest)` over
  the module's normalized source hash, its **direct** dependencies'
  surfaceHashes for that target, its placement facts, its entry-point
  declaration version, the target identity (target name plus the target
  definition's content hash, which subsumes targetVersion), and
  contractVersion. Target-definition movement therefore invalidates exactly
  the modules compiled under it, surfacing as `stale-input`; the target hash
  sits in P2's read set, the closure manifest, receipt verification, and the
  `stale-input` definition alike.
  Direct only: transitive correctness is carried by each intermediate's own
  inputKey. If a leaf changes and the intermediate regenerates to an
  identical surface, dependents above it correctly survive — the intermediate
  absorbs the change (gate 9).
- **baseStateKey** (per module): the module's committed owned-output state
  hash (its module-state/tree entry at the receipt's base). A commit's
  preconditions include baseStateKey reproduction, so same-module output
  movement is always stale even when sources are unchanged.
- **sliceHash** (per module): hash of the module's canonical compile-artifact
  slice — its full generation context bytes. This is the per-module integrity
  identity receipts bind to.
- **artifactHash** (whole compile): hash of the complete canonical artifact,
  including its scope (target, selection, graph frontier, options). Used by
  the compile determinism gates only; it is **not** a commit precondition —
  whole-compile bytes legitimately differ across unrelated head movement
  while a module's sliceHash and inputKey stand still.
- **event identity**: per-module history nodes are causal hashes,
  `H(content hash + sorted parent hashes)` (Unison's causal primitive; git's
  commit shape) — history is content-addressed, deduplicated, and
  tamper-evident, not an opaque append log.
- **hash versioning**: the store schema carries multi-hash-per-object
  indirection (a hash-version layer) from day one. Unison shipped this only
  after a v1-to-v2 rehash migration and still carries a permanent exceptions
  table of wrongly-hashed objects that escaped into the world; the lesson is
  that a shared wrong hash is unfixable debt, so the indirection and the
  determinism tests precede any shared store.

## Recorded public surfaces (maintainer ruling, 2026-07-28)

The prompt generates the code; the code defines the public API; the language
extracts and records that API at commit. Surfaces are neither authored in
prompts nor re-scanned on demand:

- At commit, the language parses the candidate's public API (Rust `pub`
  items, TS exports, Python's declared exports) with a per-target surface
  extractor — static content analysis over committed bytes, no execution —
  and records the surface and its surfaceHash as part of the module's
  committed state. The recorded surface is derived: anyone can re-extract
  from the committed output and obtain the same bytes.
- Soundness is by construction, not by hope: the language constrains the
  public-API style of generated output. Explicit exports only — no glob
  re-exports, no macro-generated public items, nothing whose public surface
  a syntactic extractor cannot see. A candidate violating the surface grammar
  is rejected at commit as a mapping-integrity failure. This closes the
  macro/glob soundness hole three reviewers found, by making the unsound
  region unrepresentable in generated code.
- Dependents' inputKeys pin recorded surfaceHashes — store facts, not scans.
  A regen that renames a public item changes the surface and correctly
  invalidates dependents (their code references those names); harness
  incremental prompts keep gratuitous renames rare.
- A surface extractor per target is part of the cost of supporting that
  target, alongside placement rules.
- The Rust surface grammar, pinned now: public items must be named `pub`
  declarations at statically visible paths; no glob re-exports
  (`pub use x::*`); no macro-generated `pub` items; `pub use` of a named
  item is allowed and is recorded as the unresolved written binding (the
  path and name exactly as written), never a resolved signature. Extraction
  stays syntactic, and the written binding suffices for dependent
  invalidation: any signature change to the re-exported item is a source
  change in its defining module, which moves that module's own surface and
  its dependents' inputKeys through the ordinary channels. TS and Python
  grammar tables follow the same shape and ship with their targets.

## The concurrency guarantee

The parallelism invariant is permanent (maintainer order):

**An operation on module M may be delayed only by operations whose footprints
conflict with M's, plus one bounded install critical section. Reads are never
delayed, and are snapshot-consistent against the store; working-tree
observation during an in-flight install reports install-in-progress, never
damage.**

The guarantee is a release property, not an S4 property. S4 ships the
write-path machinery; the read-side clause becomes true only when S8 removes
the inherited read-side recovery writes. The contract is declared active, and
advertised, only after the S8 read audit (the read half of gate 19) passes;
until then inherited porcelain read behavior is documented legacy and the
concurrency model is internal.

What exists versus what is new — stated honestly (rev 2 wrongly claimed
inheritance):

- INHERITED AND PROVEN: CAS on HEAD under a pointer lock, per-module gen
  locks, bounded rebase-retry for disjoint modules, dead-holder lock steal.
  Two simultaneous generations committed cleanly to one store on 2026-07-27.
- NEW WORK (S4), currently absent from the inherited code:
  1. **Closure staleness recheck.** Today's rebase loop rechecks only the
     module's own store entry; it never compares dependency surfaces. The
     commit path must recompute the arriving transition's inputKey and
     baseStateKey against the current head inside the retry loop and reject
     on mismatch (gate 8).
  2. **Bounded install critical section.** Today's single global install lock
     is held across snapshot diffing, content-hash verification of every
     blob, and per-file fsyncs — O(diff) work that serializes even disjoint
     writers. The redesign: all blob verification and materialization staging
     happen before acquisition; the locked body performs the footprint
     recheck and pointer/directory swaps only, bounded by the transition's
     own file count, never by content size, and never hashing content
     (gates 19-20).
  3. **Shared-aggregate discipline.** See the packaging section: today's
     crate-manifest glue reads live directories and writes outside CAS —
     a lost-update generator. New work, gated.

The commit decision table, judged per arriving transition:

| Condition against current head | Outcome |
| --- | --- |
| inputKey and baseStateKey reproduce; head unmoved | install |
| head moved; inputKey and baseStateKey reproduce; footprints disjoint from intervening writes | `head-moved-rebaseable`: rebase onto new head, install |
| inputKey fails (own source or a direct dep surface changed) | `stale-input`: recompile, regenerate |
| baseStateKey fails (own outputs moved underneath) | `base-output-changed`: regenerate against new base |
| semantic write sets overlap an intervening transition | `write-conflict`: caller intervention |
| lock contention only | `lock-contended`: operational retry, no semantic meaning |

`rebase(baseTransition, newHead)` is a pure operation with proof obligations:
every read identity and the baseStateKey still match; candidate blobs are
unchanged; write/move/delete sets are disjoint from intervening writes; shared
aggregates are re-derived from the merged head (never reused from the base
computation); derived ownership, ancestry, and structural invariants are
recomputed; the rebased transition receives a new identity linked to the
original receipt.

Every write operation has a normative footprint; the table below is the
authority (an operation not listed derives its footprint from P2 before it
ships):

| Operation | Read set | Semantic writes | Projections / physical |
| --- | --- | --- | --- |
| compile | module closure identities (source, direct surfaces, placement, target hash, contractVersion, baseStateKey) | none | none (ephemeral artifact) |
| commit | the receipt's closure identities plus the base head | module state, recorded surface, member-set delta | shared aggregates re-derived; owned output paths |
| module delete | roots identity, reverse-dependency edges, current surface, ownership records, the shared member set | surface tombstone, module-state removal, member-set delta | all old owned output paths removed; aggregates re-derived |
| move / relayout | old and new placement definitions, collision-domain ownership, container membership | placement facts | old and new paths; aggregates re-derived |
| roots / semantic-config edit | current roots identity | roots identity, graph selection state | none |
| `lint --fix` | the mapping facts the fix depends on | the edited owned records | the edited owned content paths |
| `restore` | the repair plan's base identities | exactly the plan's declared writes | exactly the plan's declared paths |
| `gc` | reachability from the heads it names | pointer state | staged deletions of unreachable objects only |

A roots change invalidates any pending unreachable-removal plan (its roots
read no longer matches) even when no dependent commit intervenes. Two
placement changes targeting one destination conflict in the collision domain.
These races are gated (gates 28, 29).

Width is unbounded by the language; 500 concurrent workers is a harness
choice. The regression ban list: no global locks (every lock module-keyed or
pointer-keyed); no whole-workspace staleness; every write operation —
including `lint --fix`, `restore`, and `gc` — declares footprints and obeys
the table; `gc` stages deletions outside any lock and swaps pointers inside,
so its critical section obeys the same bound and it never blocks writers; the
derivation cache never serializes readers; `watch`, `fsck`, and porcelain
reads are lock-free.

## Hard invariant

The language, compiler, semantic libraries, and project configuration contain
no LLM invocation, model selection, provider selection, agent command, retry
policy, or prompt-completion parser — across the CLI, the language server, the
future MCP adapter, generated modules used by those surfaces, and semantic
configuration. Moving an invocation into a helper binary or generated crate
does not satisfy it. The language also executes no target toolchain: the only
processes it runs are itself. There is no official harness: any agent
session or automation a user runs is a separately bounded consumer of the
public contracts; the language never imports one and never names one in its
own control flow.

## Mapping integrity, the enforced core

The mapping splits into three authority layers; enforcement claims follow the
layers exactly.

**Derived ownership (enforced totally).** Every output byte belongs to exactly
one module, target, transition, and source revision. Writes stay inside the
owning module's allowed output set. No output file is unattributed; no orphan
output survives its source; recorded surfaces obey the surface grammar; trees
are structurally sound; patches and line ranges are valid; the derived machine
layer (structure, spans, regions the language computes itself) is consistent
with the source. Transitions that would break a derived invariant are
rejected; every read surface reports damage.

**Derived ancestry (enforced as history).** Surviving output lines trace
through accepted patches by canonical replay. Stated plainly: when a harness
regenerates a whole file, the diff is the ancestry — line blame for rewritten
regions coarsens toward file blame unless reported claims supplement it. An
accepted cost of removing fabricated attribution.

**Reported semantics (validated, labeled, never enforced, never auto-acted
upon).** Claims that a code range implements a prompt sentence, agent
assumptions and notes. Validated for shape and bounds, stored at evidence
level reported, never upgraded because they parsed. Prompt-region-to-line
correspondence lives here — three reviewers independently confirmed it cannot
be derived, so nothing in lint or enforcement may depend on it beyond
surfacing labeled diagnostics. Legacy machine-layer sidecars remain readable
as reported evidence.

## Dead code and lint

`napl lint` owns the diagnostics the mapping proves; the unit of deadness is
authored source.

- **Unreachable napl** (renamed from "dead napl" per review: a declaration
  proves presence, never absence): a `.napl` file whose module no other
  source depends on and no declared root reaches, under an explicit
  closed-world assumption. Roots are declared in a `roots` section of the
  project's semantic configuration — each entry names a module and its kind
  (`glue`, `library-export`, `binary`) — content-addressed, with its hash in
  lint's read set. When the section is absent, unreachable-napl analysis
  refuses to run rather than run unsoundly. In this repository day one: the
  `cmd_*_io` modules consumed by the hand-written CLI shell. Findings are
  removal proposals with cascade previews, applied only on explicit approval;
  authored prompts are human property.
- **Unconsumed surface entries**: an exported symbol in a recorded surface
  that no dependent's committed content references. Reference detection over
  generated content is heuristic (paths, aliasing); diagnosis only, never
  auto-fixed, upgradeable by harness-supplied compiler metadata as evidence.
- **Module staleness** (subsumes rev 2's line-level "dead mappings," which
  three reviewers showed depended on reported-layer claims): a module whose
  outputs derive from superseded source revisions — already the status
  prompt-stale classification, surfaced by lint as well. Line-level
  outlived-its-intent findings exist only as reported-layer labeled
  diagnostics, proposal-only.

`napl lint --fix` applies only fixes that are complete, deterministic edits
over owned content and provably mapping-safe — the canonical example is
dropping a declared dependency that no generated content references. Fixes
apply through the ordinary guarded commit path as language-authored
transitions (the language may commit to its own store; that is not harness
machinery, and gates were never commit preconditions). Whether a fixed state
still builds is outside the language, as for any commit; the harness or CI
observes it. Anything requiring regeneration, judgment, an LLM, or
reported-layer claims is proposal-only. Line removals are never auto-fixed.

This amends the score-first gate order on issue #41: clippy-max, fallow, and
per-step scoring remain the project's quality bar, relocated to the
documented workflow's recommended defaults, enforced by the user's own
session; recorded, never enforced by the language.

## Determinism contract

A semantic operation is deterministic when identical explicit read sets and
the same contractVersion produce byte-identical output bytes. The compiler
implementation identity is subsumed by contractVersion: any implementation
change that can alter semantic output bytes must bump it, and gate 4 exists
to catch violations.

1. Every input is explicit and content-identified; the operation declares its
   read set.
2. Every collection has a canonical order; files use normalized
   workspace-relative paths under a portable path grammar; candidates whose
   paths collide after normalization on any supported filesystem are
   rejected.
3. Serialization is canonical and byte-pinned: field order, omission,
   newlines, separators, number and string encoding, hash algorithm, and
   per-kind domain separators.
4. Semantic identifiers are content hashes; never a timestamp, pid, hostname,
   random value, scheduling order, model, or provider.
5. Ambient environment is excluded: locale, timezone, directory spelling,
   machine identity, CPU count, network state, enumeration order.
6. Operational metadata is never hashed into semantic state; it is provenance
   linked by hash.
7. Reads do not write, with one declared exemption: a disposable derivation
   cache. Cache entries are keyed by content identity (inputKey or
   sliceHash), never by a mutable reference, so a warm hit is provably the
   same closure; entries are verified against their keys before use;
   publication is atomic; corruption falls back to recomputation; every
   command succeeds identically with the cache disabled and on a read-only
   workspace; cache-cold, cache-warm, and cache-concurrent-with-writers runs
   are byte-identical or return an honest snapshot mismatch (gates 5, 21).
8. A state transition names its base (including baseStateKey) and result;
   application fails on base mismatch per the decision table rather than
   recalculating a different transition.

Determinism does not mean surrounding processes succeed; their effects cannot
silently change the meaning or bytes of a semantic result.

## Operation classes

**Pure derivations**: parsing, validation, graph construction, changeset and
wave planning, placement and ownership, surface extraction (over committed or
candidate bytes), diagnostics, navigation, hover, attribution queries, drift
explanation, artifact construction, snapshot diffing, line ancestry,
repair-plan construction, receipt validation, lint diagnosis, cost
calculation.

**Guarded transitions**: canonical plans over a named base — write, move, and
delete sets fully known before mutation, applied through compare-and-swap
under the bounded install discipline, installing exactly the plan or
reporting an outcome from the decision table. Recovery operates on persisted
transition evidence through a deterministic decision table; process liveness,
hostname, and elapsed time never decide semantic recovery (runtime exclusion
only).

**External effects**: LLM and agent invocation, provider and model selection,
writing proposed code, running any target command, scheduling and retries,
usage collection, wall-clock measurement, git commits, filesystem watching.
Described or observed, never performed.

## compile

`napl compile <target> [--module <name>]` is the public compilation
operation: covers the changed source graph, returns dependency-ordered waves,
writes no generated code, launches no process, blocks nothing.

The artifact is ephemeral — never persisted, no lifecycle, no garbage (do not
store what deterministic recomputation reproduces). Receipts bind to
per-module sliceHashes plus inputKeys plus baseStateKeys; verification
recomputes the addressed module slices at the receipt's recorded base
identities and compares bytes. The whole-compile artifactHash, which includes
the compile's scope, serves the determinism gates and is not a commit
precondition. Compile carries a latency budget: pure derivation, sub-second
for a full workspace, sustained by the rule-7 cache, never by persistence.

Per module the artifact slice carries: the normalized source body and hash;
direct dependency surfaces and surfaceHashes (with transitive surfaces
available through queries); placement, ownership, and allowed-output
constraints including the surface grammar; the owned-output base and
baseStateKey; deterministic diagnostics and blockers; wave position; receipt
requirements. It contains no provider, model, or agent identity, no assembled
provider prompt, no credentials, no timestamps, no retry or scheduling
policy, no pricing, no test results, no model-attributed prose.

## Path and root model

Logical roots are named separately and canonically: project root, source
root, state root (`.napl/`), store root, generated root, cache root.
Canonical manifest paths are relative to the logical project root; physical
discovery paths never enter canonical bytes (clone-path determinism).
Discovery with multiple `.napl` directories resolves to the nearest state
root above the source root; the pending root-`.napl` relocation changes only
the physical mapping, not canonical paths.

## Query API

Protocol-neutral typed operations shared by CLI, LSP, and MCP adapters:
project discovery, source graph, parse trees and diagnostics, dependency
surface lookup (direct and transitive), definition and reference navigation,
hover, ownership, attribution in both directions, drift explanation, snapshot
and generation history, object fetch by identity, line ancestry, cost
calculation, receipt and telemetry lookup, recovery and repair inspection,
lint findings.

Every request names its snapshot explicitly: a workspace and store snapshot
pair, or a module inputKey with its closure manifest. Artifact and slice
hashes are checksums callers verify, never addresses — nothing persists
artifacts. Stale ambient state returns a snapshot mismatch, never an answer
from newer state under an old identity. Agents are first-class query clients:
this API is how a generating agent resolves symbols, surfaces, and contracts
instead of grepping text. Every porcelain command is a formatter over these
query results or a guarded transition — no private logic.

## Candidate ingestion and receipt

Generation produces, outside the language, a candidate output tree and a
provider-neutral receipt. Ingestion is immutable-blob-first: candidate bytes
stream into content-addressed objects, and all verification and installation
operate on ingested blobs, never by re-reading harness paths. Directories and
archives are transport; ingestion streams regular-file bytes only and
rejects links, devices, unsupported modes, duplicate normalized paths,
absolute or parent-escaping paths, oversized entries or totals, and excessive
compression ratios. The canonical output manifest binds to the resulting blob
hashes.

The receipt includes: `receiptVersion`; the per-module sliceHashes,
inputKeys, and baseStateKeys generated against; base workspace and store
snapshot hashes; the candidate tree hash; the output manifest; then, when
reported: producer identity, usage, gate observations, retries and tool
observations, agent notes and attribution claims, and evidence attached to
reported fields. The language independently recomputes everything derivable
and rejects on mismatch. A receipt cannot redirect ownership, expand a write
set, or replace derived values. Telemetry may be absent: absence is
unavailable, never zero.

## commit and notes

`napl commit --receipt <file> --candidate <dir|archive|overlay>` is the
guarded application operation. Pipeline: ingest to immutable blobs → verify
receipt identities and recompute slices → extract and record the public
surface (rejecting surface-grammar violations) → derive the complete
transition including re-derived shared aggregates → stage and pre-verify all
materialization outside any lock → enter the bounded critical section for the
footprint recheck and pointer swaps → publish the semantic transition and the
initiating receipt as separately addressed objects.

Success returns a canonical machine-readable payload: the transition
identity, the new head, the recorded surfaceHash, and the installed paths.
Failure belongs to exactly one of two families, both with machine-readable
codes, exit codes, retryability, and publication guarantees pinned in S1:

- **Semantic concurrency outcomes**, from the decision table
  (`head-moved-rebaseable` is internal and bounded; `stale-input`,
  `base-output-changed`, `write-conflict`, `lock-contended` are returned).
  These describe a valid transition meeting a moved world and are
  recompute-and-retry outcomes.
- **Terminal outcomes**, outside the table, never retried unchanged:
  `invalid-candidate` (path grammar, link/device/mode rejection, archive
  limits), `invalid-receipt` (schema, identity recomputation mismatch),
  `mapping-integrity` (surface-grammar violation, ownership violation; gate
  25's required outcome), `resource-limit` (evidence and archive bounds),
  `unsupported-version` (receiptVersion, hash version, target definition),
  `store-integrity` (damaged objects), `io-error` (durability failure).

Every outcome states whether blobs or provenance were published; no outcome
publishes semantic state partially.

Naming: `commit` is a sanctioned deviation from strict git alignment
(maintainer ruling, 2026-07-28) — semantically a napl commit can be rejected
like a push to a shared remote, and that one sentence is the taught
difference. `napl notes add --to <transition>` attaches later receipts or
observations to published history without touching semantic state — git
notes semantics exactly.

Gate results are never commit preconditions (P1). A user whose workflow
requires green gates enforces that before calling commit; the documented
workflow recommends it as the default.

## Packaging: one crate, shared aggregates

Maintainer rulings (2026-07-28): the napl module is the logical unit; the
crate is target packaging; the mapping is many-to-one. The new deterministic
core is authored one-crate from day one — modules as files within a single
crate, each module owning its file set, module surfaces as in-crate module
surfaces. The legacy 76-crate workspace is collapsed by a dedicated migration
slice (S7 below), not by the move-heal machinery: a bulk relayout is
maximally ambiguous under move detection, so it ships as a planned, recorded
migration transition once the placement model records crate membership.

Shared aggregates — the crate manifest, the crate's module list, the
workspace member list — are a function of many modules and therefore belong
to no single module's semantic write set. They are **derived projections**
in P2's sense: never edited as owned files, never conflict-bearing, always
recomputed deterministically from the merged member set inside the commit's
transition derivation (and re-derived during rebase, never reused from a base
computation). A transition's semantic write is its member-set delta; the
manifest is the projection of the merged member set. Their merge is
commutative under disjoint member changes, and gate 22 proves both halves: N
concurrent disjoint-module commits into one crate yield a manifest listing
exactly the union regardless of landing order, and the installed manifest
bytes equal a fresh derivation from the final head. The inherited glue that rewrites shared
manifests from live directory scans outside CAS is retired by S4; its
behavior is the proximate cause of the cross-module tree-contamination defect
family found in production on 2026-07-27.

## Evidence levels and validators

Every provenance fact declares how it is known: `derived`, `provider-attested`
(backed by evidence a versioned validator authenticated), `measured`
(harness-observed with a named method; absent harness attestation consumers
weight it as reported), `reported`, `unavailable` (never fabricated zeros).

Validation outcomes are distinct: `validated`, `unsupported` (no validator
for the media type), `invalid` (a validator matched and the evidence failed),
`validator-error`. Invalid evidence may be stored as reported bytes, but the
failed validation stays visible and is never presented as merely unsupported.

Validators are an open adapter surface: a `UsageValidator` trait, a registry
dispatching on media type, one generated NAPL module per provider format.
Initial roster, bounded by real sample corpuses: Claude CLI JSON envelope,
Codex CLI output, raw Anthropic and OpenAI API schemas. Raw evidence is
embedded in the store (maintainer ruling, 2026-07-28): the store is the
system of record and release one ships no external-blob policy knob.
Embedding carries a bounded-ingestion contract mirroring the archive limits:
S1 pins per-evidence-item size, per-receipt evidence total, nesting depth,
decoded size, and validator work limits, with hostile evidence fixtures. A
receipt exceeding any bound is rejected as `resource-limit` before any
provenance publishes; oversized evidence is a rejected-receipt outcome, never
partially published provenance (gate 34).
External resolvers are a documented future extension; if they ever land,
evidence availability classifies embedded, externally-resolvable, or
unavailable, and evidence whose bytes can no longer be recovered is never
presented as provider-attested.

## Telemetry and cost

Receipts may record: harness, provider, model, request identifier; token
counts (input, output, cache-read, cache-write); wall and active-agent
duration; attempt count and stop reason; tool invocations under a versioned
schema; gate commands with exit status, duration, and bounded output digests.

`napl cost` is a pure calculation over an explicit receipt set, a pinned
pricing-table version (a versioned provenance object in the store, updated by
ordinary commits), and a declared currency and rounding rule. No live prices;
unknown models or missing usage produce unknown, never zero. The JSON report
is always the complete dataset; only presentation views are trimmed.

## State and provenance separation

Semantic objects carry content hashes, graph edges, ownership, placement,
recorded surfaces, patches, and accepted transitions — never time, host, pid,
provider, model, tokens, or cost. Provenance objects link to semantic objects
by hash. History authority is causal content identity and parent links; the
monotonic display ordinal is not semantic identity; timestamps are optional
display metadata with evidence levels. Names and placement live in the
mapping layer, never in content hashes, so renames and moves are metadata
transitions that rehash nothing (Unison's names-as-metadata lesson). Legacy
ordinals and timestamps remain readable. The store is the system of record
for all recorded evidence; enforcement lives outside, memory lives inside.

## Status, repair, recovery

`napl status` is strictly observational: same snapshots in, same
classification and repair candidates out; no recovery, healing, cache
promotion, relocking, or commits. Move detection stays deterministic; single
unambiguous matches yield canonical move-repair plans; ambiguity blocks.
Repair and recovery are explicit guarded transitions applied by `restore`:
inspection produces the plan without mutation; application verifies every
precondition under the bounded install discipline and records the exact
transition. An abandoned runtime lock is an operational condition, not a
semantic event.

## Configuration

Semantic configuration removes: default model, check model, backend, agent
preset, custom agent command, provider tool lists, retry and scheduling
configuration. Prompts lose the execution-model tier. Target configuration
keeps deterministic output description only: placement, ownership, structural
requirements, the surface grammar. Gate commands leave semantic configuration
entirely; the user's session selects them, with the documented workflow
inferring from the project's own tool configuration (Cargo.toml implies cargo
test and clippy; tsconfig.json implies `tsc --noEmit` even under Vite, which
does not typecheck; a vitest config implies `vitest run`), explicit user
config overriding inference. Legacy configuration parses during the
compatibility window; removed keys produce deterministic diagnostics and a
canonical migration plan and never affect new artifacts.

## The formats are the standard

Maintainer direction (2026-07-28): extract the compiler away as far as
possible. The audit result: after the evictions, the irreducible compiler is
two functions — `compile` (bytes in, canonical context out) and `commit` (the
one guarded transaction). Everything else is readers over documented data.
Accordingly, the language is defined by its canonical formats, and the binary
is a reference implementation of them, exactly as git's object format — not
the git binary — is git's real standard:

1. the `.napl` source grammar,
2. the closure, hashing, and identity rules (governed by contractVersion),
3. the surface records and surface grammars,
4. the store object format (objects, causal events, transitions, provenance),
5. the artifact, receipt, and transition-plan contracts,
6. target definitions (below).

Alternate implementations are legitimate once they pass the compliance suite.
Governance is split explicitly: the conformance corpus governs CLI behavior
and presentation; the compliance suite governs formats and semantics. A
browser-side TypeScript store reader (playground blame, history, cost without
the Rust binary) is the expected first beneficiary; a capable harness may
implement `compile` itself and meet the language only at `commit`. The stakes
this raises are named honestly: multiple hashing implementations are exactly
how Unison earned its permanent wrong-hash exceptions table, so no second
implementation is blessed before the determinism gates and hostile fixture
corpus are brutal, and the compliance suite is the gate.

Demoting the binary is funded work, not a declaration: slice S10 owns the
standard's publication, and no alternate implementation is blessed before it
lands. Its deliverables: published normative schemas with decoder rejection
rules and resource limits; unknown-field and version-negotiation rules;
backward-compatibility and migration policy for every persisted format;
golden hash and canonical-serialization vectors; partial and corrupt-object
behavior fixtures; concurrency and crash semantics binding alternate `commit`
implementations; a versioned, implementation-neutral compliance runner not
coupled to reference internals; and at least one genuinely independent
read-only implementation (the browser store reader) passing it (gate 36).

## Targets are data

The same direction, applied to language support (maintainer motivation:
support as many programming languages as possible). The audit: the core is
target-blind everywhere except exactly three components, so a **target
definition** is those three plus the user-side toolchain adapter:

| Component | Lives | Job |
| --- | --- | --- |
| surface extractor | language | parse committed output's public API |
| surface grammar | language | constructs generated code may not use |
| placement rules | language | layout, manifest derivation, conventions |
| toolchain adapter | user side (documented workflow) | gates, diagnostics normalization |

The extension contract is falsifiable, not a slogan: adding a language
changes none of the named core interfaces (the shared extraction harness,
the surface record shape, the placement engine, the store schemas) for
targets whose languages satisfy the declared capability envelope: a pinned
tree-sitter grammar without core scanner changes, an explicit-export style
enforceable by a surface grammar, and a layout expressible in the placement
vocabulary. A language outside the envelope is a core change and is costed
as one. Every target ships and passes its own fixture battery before it is
supported: reference-parity corpus, malformed input, adversarial visibility,
extraction determinism, grammar-upgrade, placement, and manifest fixtures
(gate 35). Rust and TypeScript have passed executable spikes; Go, Java, and
Python are unproven until their executable spikes pass (placement for them
is paper-validated only, and labeled so below). Each definition carries a
`targetVersion` under the same discipline as contractVersion, subsumed by
the definition's content hash. Target definitions are content-addressed
store data.

The extraction mechanism is tree-sitter — pinned grammars plus declarative
surface queries — validated by spikes on 2026-07-28 (artifacts in the campaign scratch
directory; results summarized here because they set contract terms):

- Rust (spike 1+2): 83/83 corpus files byte-identical to a syn-based
  reference after one grammar-version bump, zero divergences, zero
  nondeterminism, loud failure on malformed input, full-corpus extraction in
  221ms. The bump itself proved the thesis: a grammar defect was fixed by
  changing a pinned version with byte-identical glue — the target updated as
  data.
- TypeScript (spike 3): 100% public-surface agreement with the TypeScript
  compiler API across 26 modules including adversarial fixtures,
  deterministic, ~6ms; the constraint rules (glob-re-export rejection and
  kin) generalized with zero shared-harness changes.

The spikes also corrected the framing, now contractual:

- A target package is **data plus a thin conforming extractor**, not pure
  data: the grammar, query, and constraints are data; normalizing selected
  nodes into signature records is a small per-language extractor behind the
  shared record contract. The shared harness and record shape contain no
  language knowledge.
- The recorded surface is **syntactic by definition**: extraction resolves
  written text, not semantics. Signature fidelity therefore requires the
  surface grammar to demand explicit annotation in generated code (no
  inferred public return types, no derived type aliases in public
  positions, no heritage on exported interfaces in TS) — the constraints
  table is load-bearing, and violations reject at commit.
- Grammar pins are per-target dependencies under targetVersion, each with
  its own hostile fixture corpus; query predicates are selection hints the
  extractor must re-validate; the malformed-input gate is file-global and
  loud.

Placement rules use a small declarative vocabulary (seven primitives plus
one-level container nesting), paper-validated against rust, ts, python, and
the go/java stress shapes; the java-style content-coupled naming case is
handled by the declared-name contract rather than a new primitive.
Field-level schema ships in S1.

## No official harness (maintainer ruling, 2026-07-28)

There is no harness product, official or otherwise. Users invoke the
language directly from whatever agent session they already run (Claude Code,
Codex, anything): the agent generates code, the user's session runs gates,
and `napl commit` is called with a receipt. What the project ships instead
is documentation: a generation-workflow document
(docs/specs/2026-07-28-generation-workflow.md, approved before S6 since it
replaces `gen`'s embedded loop) describing gate inference from the project's
own tool configuration, witnessed execution (binding gate observations to
candidate hashes; scavenged output can never bind to exact bytes and stays
reported), receipt assembly, outcome handling, and the recommended defaults
(require green gates before commit; the #41 score gates). Scheduling, width,
retry policy, and model selection belong to the user's session. Nothing in
the workflow document may add requirements to the language.

## CLI transition

Naming rule: use git's name wherever semantics match; invent only where git
has no concept; `commit` is the one sanctioned deviation, recorded above.
Porcelain-over-plumbing is explicit: porcelain formats query results or
invokes guarded transitions, with zero private logic.

| Command | Destination | Name source |
| --- | --- | --- |
| `init` | Keep; split plan from application; no model/backend/agent defaults. | git |
| `build` | Deprecated during migration, then removed; never reused. | — |
| `gen` | Warn-deprecated in the last legacy release; absent from the first deterministic release. Never a harness alias. | — |
| `compile` | Add: the pure artifact operation. | domain |
| `commit` | Add: ingestion, verification, surface recording, guarded application. Sanctioned deviation: can reject like a push. | git |
| `notes` | Add: post-publication provenance attachment. | git |
| `restore` | Add: applies repair and move-heal plans. | git |
| `status` | Keep; read-only; repair candidates as data. | git |
| `log` | Add: browse generation history per module or store-wide. | git |
| `diff` | Add: drift rendered as a patch. | git |
| `show` | Add: inspect one object — event, transition, receipt, snapshot, surface. | git |
| `blame` | Keep; snapshot reported; derived ancestry preferred, legacy labeled. | git |
| `lint` | Add: owned mapping diagnostics; `--fix` per the lint section. | universal |
| `cost` | Keep; explicit receipt scope, pinned pricing. | domain |
| `reconcile` | Agent call removed; drift evidence folds into `diff`/`status`. | — |
| `watch` | Keep as compile-on-event convenience; never invokes an agent. | domain |
| `test` | Leaves the language; users run their own toolchain; results return as recorded observations. | — |
| `gc` | Add: stages sweeps outside locks; never blocks writers. | git |
| `fsck` | Add: storage integrity (objects, causal graph), distinct from `lint` (mapping semantics). | git |
| `lsp` | Keep; shared query layer; reads never mutate. | domain |
| `cat-file`, `ls-tree`, `rev-parse` | Add: plumbing over the store. | git plumbing |

Compatibility: `gen` dies at the deterministic release boundary (an embedded
generator inside a release claiming the hard invariant would falsify it).
Removed configuration keys parse-and-diagnose for one full release, removed at
the next versioned break. Historical store readers live longest, per the
history-preservation promise.

## Migration slices

Reordered per review: boundaries before schemas, the replacement proven
before the old path dies, the relayout owned by a dedicated slice.

- **S0, freeze and characterize.** Architectural tests: no provider
  execution, provider identifiers, or model configuration in semantic
  crates; no process execution outside the temporary legacy gen path; the
  lock audit (gate 19) armed against current code to document the inherited
  violations it must eventually pass. Golden-record current behavior;
  determinism fixtures (shuffled discovery, locale, timezone, injected
  runtime identity, cache-cold/warm). Classify store fields as semantic,
  provenance, or legacy.
- **S1, boundaries and schemas.** Define the future semantic crates and
  forbidden dependency edges; separate store and query interfaces from
  cmd_gen_io before adding schemas. Then: canonical artifact-slice, receipt,
  evidence, transition-plan, closure-manifest, and surface schemas generated
  from NAPL source (the field-level closure-manifest, surface-record,
  receipt, and transition-plan schemas are S1's primary deliverable); hash
  algorithm, domain separators, hash-version indirection, and exit-code
  taxonomy pinned with hostile fixtures; legacy readers for attribution,
  machine layer, journal, telemetry.
- **S2, extract the deterministic core.** The typed pure application layer,
  authored one-crate; CLI and LSP consume the same query facts; no pure
  function reads clock, env, process state, or unordered iteration. S2 ends
  with the **surface bootstrap**: extract, validate, and commit recorded
  surfaces for every existing module and target as a recorded migration
  transition, so the store carries the facts S3's inputKeys pin. Gated by
  full-store re-extraction equality. Legacy outputs violating the surface
  grammar are recorded with an explicit nonconforming label: their recorded
  surface is still the extracted written text (invalidation keeps working),
  the label blocks new commits to that module until a conforming regen lands,
  and nothing passes silently.
- **S3, ship `compile` + queries.** Depends on the S2-migrated head:
  inputKeys are built from recorded store facts only, never demand scans.
  Byte-identical artifacts across runs, clone paths, shuffled discovery;
  sliceHashes, inputKeys, baseStateKeys exposed; the latency budget enforced
  in CI.
- **S4, ship `commit` + `notes` + the concurrency work.** Immutable
  ingestion; surface extraction and recording with the surface grammar;
  closure staleness recheck in the retry loop; the bounded install redesign;
  shared aggregates as derived projections re-derived in rebase; crash-safe
  markers; separately addressed semantic and provenance objects; the outcome
  taxonomy; blame and cost across mixed history. S4's concurrency model is
  internal: the full contract is declared active only after S8's read audit
  passes (see the concurrency section).
- **S5, the user-invoked workflow proven — the bootstrap gate.** An agent
  session invoked by the user, following the documented generation workflow
  (approved by now) and only the public contracts, generates real modules
  end to end (compile → agent → commit) in this repository, including
  regenerating modules of the deterministic core itself: acceptance is that
  core regenerations pass all gates with recorded surfaces unchanged, and
  the compiler binary rebuilds from the result. The parallel proof re-runs
  through the new path. Only after this gate is the old path redundant —
  otherwise removing `gen` strands the project unable to rebuild its own
  compiler.
- **S6, remove embedded generation.** Agent and completion paths deleted;
  model configuration and prompt model tiers removed; LLM response parsing
  out of the semantic graph; machine-layer and attribution writers replaced
  by receipt and derivation paths; `gen` removed at the release boundary.
- **S7, the legacy relayout.** The 76-crate workspace collapses into the
  one-crate layout as a planned, recorded migration transition driven by the
  placement model (not the move-heal machinery); blame continuity verified
  across the relayout.
- **S8, pure reads + lint.** Status recovery writes removed; repair via
  `restore`; `napl lint` ships with `--fix`; LSP, blame, cost, status
  provably mutation-free (gate 31). Passing the read audit activates the
  concurrency contract as a public guarantee.
- **S9, retire legacy state.** Legacy history migrated or cached without
  rewriting original bytes; committed derived views removed; prompts-at-gen
  and journal writers removed after legacy reads and blame equivalence are
  proven; compatibility readers removed only in a later versioned release.
- **S10, publish the standard.** The formats-are-the-standard deliverables
  (normative schemas, hostile fixtures, golden vectors, compatibility
  policy, the implementation-neutral compliance runner, one independent
  read-only implementation). No alternate implementation is blessed before
  this slice lands (gate 36).

The conformance corpus remains the CLI behavior specification, honestly
scoped: each slice declares its sanctioned golden changes up front, the
corpus grows compile/commit/lint scenarios as they ship, and each slice ends
byte-identical except its declared sanctions.

## Verification gates

1. Compile twice: identical bytes.
2. Clones at different absolute paths: identical bytes.
3. Shuffled discovery: identical bytes.
4. Different locale, timezone, hostname, pid, CPU count, fixed clocks:
   identical bytes — and a semantic-output change without a contractVersion
   bump fails release, enforced cross-revision: CI persists the previous
   release's canonical corpus outputs keyed by contractVersion and requires
   byte identity against them, or an explicit bump plus sanctioned new
   vectors.
5. Cache-cold vs cache-warm: identical bytes; cache disabled and read-only
   workspace: identical bytes.
6. Module-scoped and whole-changeset compiles agree on shared slice bytes.
7. Concurrent commits, disjoint footprints: both land, later one rebases.
8. A dep surface change rejects exactly its direct dependents as
   `stale-input`; unrelated modules unaffected.
9. A leaf change absorbed by an intermediate (surface unchanged) does not
   invalidate higher dependents.
10. Same-module concurrent commits: exactly one winner; the loser's retry
    against a moved output base returns `base-output-changed`, never a
    silent overwrite.
11. Crash at every persisted application step: deterministic recovery plan.
12. Candidate files tampered after ingestion begins: installation unaffected
    (immutable blobs) or rejected, never mixed.
13. Tampered artifact slice, base tree, result tree, receipt, manifest, or
    evidence: each fails before semantic publication.
14. Same semantic transition, different telemetry: identity unchanged.
15. Telemetry omitted: unavailable, never zero.
16. Evidence failing its validator: `invalid`, distinguishable from
    `unsupported`.
17. Legacy plus new history through blame: ancestry correct; rewritten-region
    coarsening matches the documented rule.
18. Cost twice over one receipt set and pricing version: identical bytes.
19. Lock audit: every acquisition module-keyed or pointer-keyed; no critical
    section contains compilation, content hashing, or candidate
    verification.
20. Install-lock hold time bounded by transition file count, independent of
    content size, measured under load.
21. Cache-warm reads concurrent with a committing writer: the read reflects
    the closure it names or returns a snapshot mismatch, never a stale hit
    under a new identity.
22. N concurrent disjoint-module commits into one crate: the shared manifest
    lists exactly the union of members regardless of landing order, no
    member dropped, and the installed manifest bytes equal a fresh
    derivation from the final head.
23. An unreachable-napl removal racing a commit to a dependent: footprints
    intersect on the removed surface; exactly one wins, the loser is
    rejected.
24. The shipping binary and semantic dependency graph contain no provider
    launcher, model resolver, completion client, or agent retry loop; under
    a process-execution audit across the conformance corpus, the language
    spawns no process other than itself.
25. Surface-grammar violations (glob re-export, macro-generated public item)
    in a candidate are rejected at commit as `mapping-integrity` failures.
26. S5 bootstrap acceptance: a user-invoked agent session regenerates
    modules of the deterministic core through compile → agent → commit,
    using only public contracts; all gates pass,
    recorded surfaces unchanged, and the compiler binary rebuilds from the
    result before `gen` is removed.
27. S7 relayout acceptance: the 76-crate collapse preserves buildability,
    ownership, recorded surfaces, and blame continuity across the migration
    transition.
28. A roots change racing an unreachable-removal plan: the plan is stale
    even when no dependent commit intervened.
29. Two placement moves into one destination: collision-domain footprints
    intersect; exactly one wins.
30. Module deletion removes every owned output path, the surface record,
    and the module's aggregate membership; nothing orphaned survives.
31. Every observational command succeeds on a read-only workspace with the
    cache disabled and performs no mutation.
32. `gc` concurrent with an advancing head: no writer blocked, no object
    reachable from any named head deleted.
33. The S2 surface bootstrap: full-store re-extraction over the migrated
    head is byte-equal to the recorded surfaces; nonconforming legacy
    modules carry the label and reject new nonconforming commits.
34. Evidence bounds: receipts exceeding any pinned evidence limit are
    rejected as `resource-limit` with nothing partially published; hostile
    evidence fixtures (decompression bombs, deep nesting, validator traps)
    all reject.
35. Per-target battery: extractor reference-parity, malformed-input
    loudness, adversarial visibility, extraction determinism,
    grammar-upgrade under a pinned-version bump, placement and manifest
    fixtures; a target ships only green.
36. Format compliance: the compliance runner passes against an independent
    implementation (the browser store reader) before any alternate
    implementation is blessed.

## Non-goals

History is preserved; legacy fields are labeled by their actual evidence
class, not retroactively proven. The first release does not standardize one
agent workflow, require a provider, require telemetry for validity,
authenticate every usage format, prevent a harness from lying, or make
arbitrary test commands reproducible. No HTTP transport is chosen and MCP is
not authoritative: typed operations and canonical JSON are authoritative;
wire adapters are replaceable. Distribution (store sync between machines) is
out of scope for the first release; when it lands, it follows the
content-addressed exchange pattern with receiver-side re-hash verification
and staged out-of-order ingestion.

## Fixed decisions

- The language never invokes an LLM and never executes a target toolchain.
- Scope is ownership (P1); composition is footprint scoping (P2): conflict =
  semantic write/write overlap or an accepted write invalidating a read set;
  derived projections are recomputed from the winning merged head and never
  conflict; every write operation has a normative footprint-table entry.
- Public surfaces are extracted from generated output at commit and recorded
  as store data; the surface grammar constrains generated public APIs so
  extraction is sound by construction; extraction is syntactic and named
  re-exports are recorded as written; per-target extractors are part of
  target support; the S2 surface bootstrap populates recorded surfaces for
  the existing store before S3 needs them.
- inputKey is per module and per target, pins direct dependency surfaces
  plus the target-definition hash; intermediates absorb leaf changes;
  baseStateKey makes same-module output movement always visible.
- Integrity is per-module (sliceHash); the whole-compile artifactHash serves
  determinism gates only and never gates commit.
- The artifact is ephemeral; identity is derived; verification recomputes.
- contractVersion is defined, owned by the language, and subsumes compiler
  implementation identity; hash versioning and multi-hash indirection exist
  from day one.
- Events are causal hashes over content plus parents; names and placement
  are metadata that rehash nothing.
- Candidate ingestion is immutable-blob-first with a hardened path grammar.
- `napl commit` (sanctioned naming deviation) and `napl notes` are the write
  operations, with a two-family outcome taxonomy (semantic concurrency
  outcomes vs terminal outcomes) and pinned exit codes.
- Shared crate aggregates are derived projections recomputed inside
  transitions, commutative under disjoint changes; the new core is one-crate
  from day one; the legacy relayout is slice S7.
- The concurrency contract is a release property: S4 ships it internally,
  S8's read audit activates it publicly.
- The standard is funded: S10 publishes schemas, vectors, hostile fixtures,
  and the compliance runner; no alternate implementation blessed before it.
- Target support is a falsifiable extension contract over a declared
  capability envelope, proven per target by the gate-35 battery; Go, Java,
  Python are unproven until executable spikes pass.
- Evidence embedding is bounded; oversized receipts reject as
  `resource-limit` with nothing partially published.
- Mapping integrity is three-layered; nothing enforceable depends on
  reported claims; line-level intent findings are proposal-only.
- `lint --fix` commits its own deterministic mapping-safe fixes through the
  guarded path; everything else is proposals.
- Gate commands, model configuration, scheduling, and score gates live
  outside the language, in the user's own session under the documented
  workflow defaults; the store records their observations as evidence.
- `gen` is absent from the first deterministic release; config keys get one
  parse-only release; store readers live longest.
- The parallelism invariant is permanent, with the lock audit and the
  parallelism battery as standing CI.

