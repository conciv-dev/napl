# Store rewrite implementation plan

Date: 2026-07-25. Status: rev 3. Rev 2's review (RETHINK, 4 findings, transcript `store-plan-codex-r2.txt`) is folded: C3/C4 became an executable two-part landing protocol (candidate commit authored and smoked in an isolated worktree, activation as one ref transition plus idempotent staged-store install, rollback boundary at the activation sequence), the wasm and fixture-builder store variants moved into C1 and wire at the landing, the derivation-failure and reword-event scenario families were restored, and the full lock lifecycle became explicit store_txn_core obligations with inventory rows. Rev 1 was reviewed adversarially (codex, RETHINK, 6 findings, transcript `store-plan-codex-r1.txt`); rev 2 folds all of them: the authority seam now lands atomically in one commit instead of per-consumer flips, Phase A is reordered so the reducer is generated after the diff engine against a pinned provider interface, migration gets a recovery package with a defined rollback boundary, the design's full scenario inventory is mapped into the plan with owners, the transaction protocol is decomposed into named obligations, and hand-written non-Rust work is declared honestly. Design of record: `docs/specs/2026-07-25-journal-store-design.md` (rev 5). Where this plan and the design disagree, the design wins and the plan is corrected.

## The data structure being built (recap; the design is normative)

The store is a **content-addressed Merkle DAG**, git's model generalized to NAPL provenance:

- **Objects**, immutable files named by the SHA-256 of their typed envelope (`napl-store <kind> v<hashFormatVersion> <len>\n<payload>`): `blob` (raw bytes: prompt files, generated files, derivations, bundles, diagnostics), `block-index` (the two-level prompt segmentation: atom records `(contentHash, atomIndex)` plus sentence sub-span records `(parentAtomIndex, subIndex, contentHash)`, all with byte and line spans), `tree` (git-style Merkle directory trees over generated files), `module-state` (one module's complete state as hashes: prompt blob, block-index, mapl, per-target generated tree, attribution, ir), `event` (one provenance step: gen, reword, reconcile, move, derivation, audit, revert, legacy; parents, target, ordinal, outcome, stateBefore, stateAfter), `snapshot` (a commit: parents, seq, sorted root map module to module-state plus event-head).
- **One mutable ref**: `HEAD`, the current snapshot hash, updated by lock-based compare-and-swap.
- **Merkle property**: every hash covers its children's hashes, so one changed sentence changes one path of hashes to the root, and every diff walks only hash-differing paths, O(changed). Prompt bodies deliberately use the flat two-level index instead of a balanced tree (small documents; duplicate-content leaves make tree shape ambiguous); the DAG is Merkle everywhere else it pays.
- **Views, never authority**: `map.json`, the workspace manifest, and the live tree are materialized from HEAD by a monotonic serialized installer with a durable `INSTALLED` stamp.
- **Concurrency**: object writes are lock-free (grow-only content-addressed set); coordination lives only in the HEAD lock, per-module conflict-domain locks, and the INSTALL lock.

## Ground rules

- **Execution model**: direct rewrite. Intermediate conformance red is acceptable; the finish line is the consolidated gate battery. No shadow store, no dual-write, and, per the design's authority rule, **no interim authority states**: the seam swap is atomic (Phase C).
- **Bootstrap invariant** (the one hard constraint, enforced per the design): step zero pins a copy of the current shipping binary at an independent path outside the cargo workspace and verifies it runs; it is re-verified before every generation batch until handover. All new store crates are ADDITIVE until the landing: new workspace members, no existing seam touched, and the pinned binary's legacy state inputs (journal.jsonl, map.json, prompts-at-gen) are not migrated, moved, or reformatted before the handover checkpoint. Handover requires the candidate binary to pass a full disposable-copy smoke (below). A landing that fails is rolled back per the recovery package; the pinned binary stays the generator of record.
- **Prompts-only, honestly scoped**: all Rust deliverables are `.napl` prompts targeting rust, hand-written change limited to the existing glue seams (dispatch lines in main, re-export adapters). Declared hand-written non-Rust surfaces (the policy's site exemption plus conformance infrastructure, which has always been hand-written TS): the conformance harness gains crash-injection and synchronized-barrier support; the site replay fixture builder and its validator move to `eventGraph`; the wasm pkg is rebuilt (binary artifact, committed as today). These are enumerated deliverables with their own review, not incidental.
- **Lane discipline**: this campaign owns `src/` exclusively, plus the conformance corpus, wasm bindings, and site fixture builder at their assigned steps. Serial with the em-dash lane; starts after it lands. One napl-gen opus agent at a time on `src/`, 170k/205k watchdogs, running checkpoints, codex review before every commit, orchestrator verifies and commits explicit paths.
- **Gens**: foreground, timeout 600000, always from `src/`. Expected-no-op discipline where it applies.

## Phase A: pure store core (additive, zero risk to the binary)

Dependency order, corrected per review: the reducer is generated LAST, after the diff engine, so its `bundleSince` query composes on real alignment logic instead of a forward promise.

1. `store_hash`: envelope, SHA-256 naming, canonical JSON rules, the read verifier. Pure.
2. `store_objects`: strict serde types for every object kind, the `unknown` state sentinel, legacy events, the non-advancing outcome rule. Pure.
3. `store_blocks`: two-level segmentation (atoms, sentence sub-spans, protected spans, conservative degradation), exact byte reconstruction. Carries the campaign's largest hand-authored test corpus (protected-span and boundary cases).
4. `store_tree`: Merkle directory trees, build and diff. Pure.
5. `store_diff`: hierarchical alignment (atoms-first LCS, sub-spans within matched prose atoms, nearest-index tie-break, old and new indices at both levels), attribution intersection with deliberate same-line coarsening, bundle rendering. Pure.
6. `store_reduce`: the typed query layer per the design's consumer matrix with legacy capabilities, spine-walking only. Generated against the **pinned provider interface** (below), composing on `store_diff` for bundle queries.

**Pinned provider interface** (fixed in this plan before any Phase A prompt is authored, so no prompt invents a cross-crate contract): a synchronous read trait exposing exactly `objectBytes(hash) -> Option<bytes>` (envelope bytes, caller verifies via `store_hash`) and `headSnapshotHash() -> Option<hash>`. `store_reduce` and `store_diff` depend only on this trait; unit corpora feed in-memory providers; Phase B's `store_io` implements the same trait, with an integration test proving both providers answer identically over a fixture store.

Phase A gate: all new crates green in the generated workspace; existing conformance corpus untouched and fully green.

## Phase B: store I/O and migration (additive still)

The transaction protocol is decomposed into named obligations, each a distinct prompt section with named tests; a plausible shell that silently misses one cannot pass its corpus:

7. `store_txn_core` (pure): marker classification and the recovery decision table (ancestor tests, pre-HEAD-window preservation, dead-owner rules, idempotent attempt-to-event conversion keyed by attempt id), install-step planning (tree diff to ordered steps, stamp-last), the **complete lock lifecycle as a decision core**: exclusive-creation semantics, token-checked release, same-host pid plus start-time liveness, malformed-lock treatment (held-and-stale-eligible, never trusted), atomic rename-aside steal decisions, and steal serialization under the janitor lock; and the three-way path classification as a total function. Each lifecycle rule carries a named test in the crate corpus and a scenario inventory row.
8. `store_io` (shell over the core), obligations enumerated: object publication (single no-replace-link primitive, EEXIST verify); HEAD read and lock-based CAS with the normative fsync order; per-transaction commit markers; attempt markers with completed records; copy-based hermetic staging (transitive path-dep closure, manifest projection with workspace inheritance, unique CARGO_TARGET_DIR, seeded staging lockfile, no-hardlink enforcement with an inode-separation test); the monotonic stabilized installer (install-side fsync rules, INSTALLED stamp written last, reader behavior when INSTALLED differs from HEAD); startup recovery invoked by every command; the janitor.
9. `migrate_core` plus `migrate_io`: the audit classifier and both commands. Migration output is staged in a sibling temporary directory and verified before any activation; activation itself happens only inside the Phase C landing.

Hard checkpoint: `napl migrate --audit` runs against the LIVE ledger (with the two known scars as pinned expected findings) and its report is sanctioned by the maintainer before Phase C begins.

Phase B gate: audit sanctioned; fixture-ledger migration round-trips in the staging directory; the transaction core's decision-table corpus passes; the provider integration test passes.

## Phase C: the atomic landing (one commit, one authority)

Corrected per review: consumer changes are generated and reviewed separately but land together. There is no window where the binary writes state some reader cannot read.

- **C1, additive preparation**: generate every consumer's store-backed variant behind the seam without wiring it: `cmd_gen_io` (full transaction protocol), `cmd_status_io` and `statusclass_io`, `cmd_blame_io`, `cmd_reconcile_io`, `incremental` and `gen_prompt_diff` (bundle rendering), `driftdetect_replay` and healing, `lsp_state_io`, watch, **plus the downstream store readers: the wasm bindings' store-backed variants and the site fixture builder's `eventGraph` variant**, so that the landing wires every consumer in the design's matrix, not just CLI commands. Each is a reviewed commit; none is reachable from dispatch or build entry points yet; the shipping binary is untouched.
- **C2, recovery package**: byte-for-byte backups of every legacy authority input (journal.jsonl, map.json, prompts-at-gen, current generated tree manifest hashes) recorded with tree-cleanliness state; a written, tested restore procedure (exercised on a disposable copy); an explicit rollback boundary: before the landing commit, rollback is `git revert` plus restore-package; after the landing and migration verification, rollback means store-level revert snapshots, never resurrecting the journal.
- **C3, candidate construction and smoke (the executable landing protocol, part one)**: the "prospective seam" is a concrete artifact, not an idea. In an isolated git worktree, author the **candidate commit**: the dispatch swap for all commands, wiring of the wasm and fixture-builder variants, help surfaces, and view-writer changes, all as committed tree content. Build the candidate binary from that worktree. Run the full smoke there against a copy of the live state: `napl migrate --audit` (must match the sanctioned report), `napl migrate` (producing the deterministic staged store output), `status`, `blame`, a scratch-module gen end to end, LSP startup, wasm bindings and fixture builder reading the migrated store. **The rebuilt wasm pkg artifact is part of the candidate commit itself** (built and committed in the worktree during candidate construction), so no checked-in artifact remains on the legacy implementation after activation. Only a fully green candidate run authorizes activation. The candidate commit's hash is recorded; activation uses that exact commit, no rebuild of content.
- **C4, activation (the executable landing protocol, part two)**: tag `pre-store` at the current main. The activation sequence, in order, with the pinned legacy binary and the restore package retained throughout: (1) fast-forward main to the already-tested candidate commit (one ref transition; nothing is authored at activation time); (2) install the verified staged store output into `.napl/store/` and move journal.jsonl to `journal.jsonl.migrated` (the staged output was produced and verified in C3; this step is a copy plus a rename, both idempotent and restartable from the recovery package); (3) build the binary from the activated commit and run the post-activation verification: bootstrap smoke (disposable scratch-module gen), `status`, CLI-output parity spot checks. **The rollback boundary is this activation sequence**: any failure before post-activation verification passes reverts the ref to `pre-store` and runs the tested restore procedure; after verification passes, rollback means store-level revert snapshots, never resurrecting the journal.
- **C5, conformance golden rewrite**: sanctioned per family against the scenario inventory below, with the traceability table (see Test traceability). Maintainer ruling (2026-07-25): the em-dash lane's five golden-blocked prompts (cmd_blame_io, cmd_init_io, cmd_reconcile_io, cmd_watch_io, lsp_hover_render) fold into this step; their pending prompt edits regen here and their golden updates are sanctioned in the same pass, not as a separate slice.
- **C6, downstream artifacts**: site fixtures regenerated from the already-wired builder (inert test data; the site keeps running on existing fixtures until this lands); site e2e rerun. (Code variants and the wasm pkg artifact landed with the candidate commit; this step is fixture regeneration and extended verification only.)

## Phase D: parallel execution and the changeset compiler

10. Conflict domains live (planned-write-set function, commit-time revalidation), per-domain locks replace the global gen.lock, hermetic staging under real concurrency.
11. The changeset compiler (the rewrite's end goal): `gen_batch_core`, a pure planner (stale-set from structural diff, dependency ordering from `deps:`, concurrency waves by disjoint conflict domains), plus the wave driver in `cmd_gen_io`. No-argument `napl gen` compiles the whole edited changeset in one operation: parallel gens within waves, shared `batchId` on all events, halted dependents isolated from unrelated chains, one per-module verdict report.

## Phase E: migration cleanup (after the end gates pass)

Maintainer ruling: migration machinery is one-shot (v0, no external users). Tag `pre-migrate-removal`, then one cleanup commit: delete the `migrate_core` and `migrate_io` prompts and crates, the `migrate` dispatch, their conformance scenarios (sanctioned removal), the recovery-package backups, and `journal.jsonl.migrated` (git history is the archive). Legacy-event read support in `store_objects` and `store_reduce` stays permanently, with its scenarios. Gate: full corpus green after removal.

## Scenario inventory mapping (binding; from design rev 5)

Every family, its owner, and its harness needs. TS-harness column marks families needing hand-written harness support (crash injection, barriers).

| Family | Owner phase / crate | Harness |
|---|---|---|
| Object round-trip, envelope pinning | A: store_hash, store_objects | standard |
| Block segmentation stability, protected spans | A: store_blocks | standard |
| segVersion rebuild | A: store_blocks | standard |
| Occurrence alignment under insertion; hierarchical alignment after paragraph re-split | A: store_diff | standard |
| Attribution coarsening, two sentences one line | A: store_diff | standard |
| Legacy capability answers (exact, partial, unsupported) | A: store_reduce | standard |
| HEAD CAS conflict, disjoint rebase | B: store_io | barriers |
| Domain revalidation abort | B/D: store_io | standard |
| Integrity failure on corruption (loud, no skip) | B: store_io | standard |
| Interrupted-install roll-forward | B: store_io | crash injection |
| Installed-stamp-written-last durability | B: store_io | crash injection |
| Install stabilization loop, HEAD advances mid-install | B: store_io | barriers |
| Marker-ancestor cleanup; pre-HEAD-window preservation | B: store_txn_core | crash injection |
| Monotonic install under two committed markers | B: store_io | barriers |
| Attempt-marker to interrupted-event recovery, duplicate prevention | B: store_txn_core | crash injection |
| Interrupted gen and derivation outcome events | B: store_io | crash injection |
| Derivation-failure events (completed failed derivation: outcome recorded, authority unadvanced, diagnostics referenced) | B: store_io | standard |
| Reword event serialization and reduction (the kind exists in the object model now; the command comes later) | A: store_objects, store_reduce | standard |
| Lock lifecycle (exclusive create, token release, liveness, malformed locks, rename-aside steal under janitor lock) | B: store_txn_core, store_io | crash injection |
| Staged-dependency mutation cannot reach the store | B: store_io | standard |
| Hermetic staging: path deps, workspace inheritance, target-dir isolation | B: store_io | standard |
| Migration audit classifications; migration abort | B: migrate_core (removed in E) | standard |
| Revert snapshots | B: store_io | standard |
| Ordinal allocation under contention | B: store_io | barriers |
| Grouped-crate domain collision | D | barriers |
| New-module (unborn crate) domain discovery | D | standard |
| Two-lane run with forced commit/install overlap | D | barriers |
| Whole-changeset compile (waves, batchId, halted dependents) | D: gen_batch_core | standard |
| Kill-at-every-window crash matrix | B/C | crash injection |
| CLI-output parity on the migrated store | C | standard |
| Path-classification totality (every pipeline write classified) | B | standard |

## End gate battery (the finish line, all from the landed binary)

- Full conformance corpus green, byte-identical under the sanctioned goldens.
- Workspace tests, generated-workspace tests, equivalence harness, clippy on toolchain crates.
- Migration verified on the live ledger: CLI-output parity, audit report matching the sanctioned version.
- Crash matrix: kill-at-every-window tests green.
- Bundle equivalence: expected-no-op asserted by empty bundles reproduces today's no-op verdicts across a force-regen sweep.
- Two-lane concurrent gen run with forced overlap.
- Whole-changeset compile scenario green: multiple prompts edited across dependency levels, one no-argument `napl gen`, one batchId, one report; halted-dependent case proves unrelated chains complete. This is the acceptance bar that makes the language usable.
- `napl status` clean across all modules; store integrity walk (every reachable object hash-verified).
- Measurements recorded: object counts (per gen and post-migration), commit critical-section latency against its pinned budget.

## Test traceability (binding)

This is a complex data type; coverage is enforced, not aspirational. The scenario inventory above is the checklist: at C5 a traceability table maps every family to its concrete scenario files, one to many, no family uncovered; the adversarial reviewer verifies the table before the checkpoint is sanctioned. Layered under it: every pure crate ships its frontmatter given/expect suite; the intricate cores (`store_blocks`, `store_diff`, `store_reduce`, `store_txn_core`, `gen_batch_core`) each get a dedicated hand-authored unit corpus in the equivalence-harness style; every object kind has round-trip plus envelope pinning. A family with no failing-case test (not just happy path) does not count as covered.

## Checkpoints requiring the maintainer

1. Sanction the live-ledger audit report (end of Phase B).
2. Authorize the landing after the disposable-copy smoke (C3 to C4).
3. Sanction the conformance golden rewrite (C5).
4. Final review of the gate battery before the closing commit; then authorize Phase E cleanup.

## Explicitly deferred (recorded, not in this campaign)

Reword implementation (builds on the bundle engine, next campaign), `formatter:`/`linter:` frontmatter feature (own spec), store GC and squash, sync/distribution, pack/SQLite escape hatch, `napl store reset`.

## Open verification tasks folded into Phase A prompts

- Grep-verify the 16-consumer list against every prompt touching journal, map, or prompts-at-gen state before writing `store_reduce`'s prompt.
- Inspect the derivation writers to fix whether mapl and IR sit per module or per target in `module-state`.
- Measure the live ledger (object-count estimate) before authoring conformance goldens.
