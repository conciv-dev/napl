# Store rewrite implementation plan

Date: 2026-07-25. Status: rev 1, awaiting adversarial review. Design of record: `docs/specs/2026-07-25-journal-store-design.md` (rev 4 plus maintainer rulings: two-level block index, direct-rewrite execution model). This plan turns the design into an executable prompts-only campaign. Everything new is authored as `.napl` prompts targeting rust; hand-written change is limited to the existing glue seams. Precedence: where this plan and the design disagree, the design wins and the plan is corrected.

## Ground rules

- **Execution model**: direct rewrite. Intermediate conformance red is acceptable; the finish line is the consolidated gate battery. No shadow store, no dual-write.
- **Bootstrap invariant** (the one hard constraint, enforced per the design's Execution model): the current shipping binary generates the new modules, and the toolchain is self-hosted. Step zero of the campaign pins a copy of the shipping binary at an independent path outside the cargo workspace and verifies it runs; it is re-verified before every generation batch until handover. All new store crates are ADDITIVE until the reseam step: they join the generated workspace as new members without touching any existing seam, and the pinned binary's legacy state inputs (journal.jsonl, map.json, prompts-at-gen) are not migrated, moved, or reformatted before the handover checkpoint. Handover: the reseamed candidate must pass a bootstrap smoke (generate one disposable scratch module end to end) before the authority seam swap and `napl migrate` run. A reseam step that breaks the candidate is reverted; the pinned binary stays the generator of record.
- **Lane discipline**: this campaign owns `src/` exclusively (prompts, generated workspace, `.napl` state) plus, at the end, the conformance corpus, the wasm bindings, and the site fixture builder. It is serial with the em-dash lane and starts only after that lane lands. Site and docs surfaces stay untouched until the fixture-builder step.
- **Orchestration**: napl-gen opus agents, one at a time on `src/` (shared state is inherently serial), 170k/205k watchdogs, running checkpoint files, codex review before every commit, orchestrator verifies and commits with explicit paths.
- **Gens**: foreground, timeout 600000, always from `src/`. Expected-no-op discipline everywhere it applies.

## Phase A: pure store core (additive, zero risk to the binary)

New generated member crates, dependency order. Each is a normal prompt-authored module: frontmatter tests, gen, equivalence-style unit corpus where the logic is intricate (segmentation, alignment, reduction).

1. `store_hash`: the envelope (`napl-store <kind> v<hashFormatVersion> <len>\n<payload>`), SHA-256 naming, canonical JSON rules (sorted keys, single line, trailing LF), the read verifier (used later by both read and any future receive path). Pure.
2. `store_objects`: serde types for every object kind (blob is bytes-only and bypasses JSON; block-index, tree, module-state, event with all kind payloads and the non-advancing rule, snapshot, the `unknown` state sentinel, legacy events). Strict parsing, deny unknown fields. Pure.
3. `store_blocks`: the two-level segmentation. Level one: frontmatter per top-level field plus markdown block boundaries. Level two: sentence sub-spans with the pinned rule set (terminator plus whitespace plus opener; protected spans: backticked code, fenced blocks, version and path patterns, pinned abbreviation list; uncertain splits degrade to the enclosing atom). Byte and line spans against the prompt blob; exact reconstruction property tested. This module carries the largest hand-authored test corpus of the campaign (the splitter's protected-span cases).
4. `store_tree`: git-style tree objects over generated files, build and diff. Pure.
5. `store_reduce`: the typed query layer per the design's consumer matrix, including legacy capabilities (exact, partial, unsupported). Spine-walking only, never full-scan. Pure over an object-provider trait so unit tests feed in-memory objects.
6. `store_diff`: occurrence alignment (LCS over content hashes, nearest-index tie-break, old and new indices reported), sub-span level with atom fallback, attribution intersection, bundle rendering. Pure.

Phase A gate (internal, not the end battery): all new crates green in the generated workspace, existing conformance corpus still fully green because nothing existing changed.

## Phase B: store I/O and migration (additive still)

7. `store_io`: object publication (no-replace link, EEXIST verify), HEAD read and lock-based CAS with the normative durability order, the three lock kinds, per-transaction commit markers, attempt markers with completed records, the monotonic stabilized installer with the INSTALLED stamp, the janitor. This is the largest I/O shell of the campaign; its pure decision logic (marker classification, recovery decisions, install-step planning) is factored into a `store_txn_core` sibling pure crate so the shell stays thin, matching the campaign's shell pattern.
8. `migrate_core` plus `migrate_io`: the audit classifier (exact, missing-prefix, inconsistent-before, inconsistent-after, unreconstructable; both hashes verified; moves, deletions, multi-entry paths, corrupt lines) and the two commands. `napl migrate --audit` runs against the LIVE ledger as soon as this lands; its report on the real 231-entry journal (with the two known scars as pinned expected findings) is presented to the maintainer for sanctioning before the reseam phase begins. This is the plan's first hard checkpoint.

Phase B gate: audit report sanctioned by the maintainer; migration of a fixture ledger round-trips; crash-window unit scenarios for the transaction core pass.

## Phase C: the reseam (the risky step, one commit chain, tagged)

Tag `pre-store` immediately before this phase (rust-final pattern: single-revert safety).

9. Consumer flips, one commit each where separable, binary rebuilt and smoke-tested after every commit (`napl status` plus one expected-no-op gen on a scratch module; a broken smoke test halts the phase and reverts the commit): `cmd_gen_io` (transaction protocol replaces journal append and direct tree writes), `cmd_status_io` and `statusclass_io`, `cmd_blame_io`, `cmd_reconcile_io`, `incremental` and `gen_prompt_diff` (bundle rendering), `driftdetect_replay` and healing consumers, `lsp_state_io` (fail-soft reads through the reducer), watch path. `map.json` becomes the stamped view; the manifest writer moves into the installer; prompts-at-gen directory retired behind `promptBytesAtHead`.
10. `napl migrate` on the live ledger (per the sanctioned audit), journal.jsonl to `journal.jsonl.migrated`.
11. Conformance corpus rewrite: goldens sanctioned per scenario family; the new families from the design (envelope pinning, CAS conflict, marker semantics, install stabilization, stamp durability, interrupted events, hermetic staging, migration classifications, legacy capabilities, revert snapshots, segmentation stability, alignment under insertion, ordinal contention) authored as scenarios with the fake-agent harness.
12. Downstream consumers: wasm bindings (`blameReplay`, `driftDetect`) re-pointed at reducer queries; site replay fixture builder re-pointed at `eventGraph` (legacy nodes render from payloads); fixtures regenerated; site e2e rerun.

## Phase D: parallel execution

13. Conflict domains live (planned-write-set function, revalidation), per-domain locks replace the global gen.lock, hermetic staging workspaces exercised under real concurrency.
14. The changeset compiler (the rewrite's end goal): `gen_batch_core`, a pure planner (stale-set from structural diff, dependency ordering from `deps:`, concurrency waves by disjoint conflict domains), plus the wave driver in `cmd_gen_io`. No-argument `napl gen` compiles the whole edited changeset in one operation: parallel gens within waves, shared `batchId` on all events, halted dependents isolated from unrelated chains, one per-module verdict report.

## Phase E: migration cleanup (after the end gates pass)

Maintainer ruling: the migration machinery is one-shot (v0, no external users). Tag `pre-migrate-removal`, then one cleanup commit: delete the `migrate_core` and `migrate_io` prompts and crates, the `migrate` command seam, their conformance scenarios (sanctioned removal), and `journal.jsonl.migrated`. Legacy-event read support in `store_objects` and `store_reduce` stays permanently, with its scenarios, because the migrated ledger carries legacy events forever. Gate: full corpus green after removal.

## End gate battery (the finish line, all from the reseamed binary)

- Full conformance corpus green, byte-identical under the sanctioned goldens.
- Workspace tests, generated-workspace tests, equivalence harness, clippy on toolchain crates.
- Migration verified on the live ledger: CLI-output parity per the design's parity rule, audit report matching the sanctioned version.
- Crash matrix: kill-at-every-window tests for the transaction protocol.
- Bundle equivalence: expected-no-op asserted by empty bundles reproduces today's no-op verdicts across a force-regen sweep.
- Two-lane concurrent gen conformance run (Phase D proof).
- Whole-changeset compile scenario: multiple prompts edited across dependency levels (two modules sharing a wave, a dependent forced into a later wave), one no-argument `napl gen`, one batchId, one report, all green; plus the halted-dependent case proving unrelated chains complete. This is the acceptance bar that makes the language usable: whole-change compilation, not module-by-module gens.
- `napl status` clean across all modules; store integrity walk (every reachable object hash-verified).
- Measurements recorded: object counts (per gen and post-migration), commit critical-section latency against its pinned budget.

## Checkpoints requiring the maintainer

1. Sanction the live-ledger audit report (end of Phase B).
2. Sanction the conformance golden rewrite (Phase C step 11).
3. Final review of the gate battery results before the campaign's closing commit.

## Explicitly deferred (recorded, not in this campaign)

Reword implementation (builds on the bundle engine, next campaign), `formatter:`/`linter:` frontmatter feature (own spec), store GC and squash, sync/distribution, pack/SQLite escape hatch, `napl store reset`.

## Open verification tasks folded into Phase A prompts

- Grep-verify the 16-consumer list against every prompt touching journal, map, or prompts-at-gen state before writing `store_reduce`'s prompt, so the query matrix is complete at authoring time.
- Inspect the derivation writers to fix whether mapl and IR sit per module or per target in `module-state` (design left the slot mobile).
- Measure the live ledger (object-count estimate) before authoring conformance goldens.
