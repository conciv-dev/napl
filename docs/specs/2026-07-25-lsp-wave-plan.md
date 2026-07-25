# lsp wave: the last hand-written surface

Date: 2026-07-25. Status: rev 2 after adversarial review round 1 (gpt-5.6-sol: rethink; all findings restructured into this rev). Prerequisite: shell wave complete (batch 6 gates green). After this wave: full fixpoint, then rust-final.

## Survey, corrected classification

napl-lsp: 1752 LOC, 12 files, thin adapter over napl-core, NO production state writes (verified; only testkit.rs writes, and only fixtures).

The rev 1 pure/shell split was wrong: hover.rs, navigation.rs, context.rs, and classify.rs mix filesystem reads with their transforms; only ml.rs, convert.rs, and diagnostics.rs are pure today. The wave therefore has an extraction step BEFORE any generation, mirroring the cmd_gen decomposition precedent:

- L0 (hand-written mechanical refactor, allowed pre-rust-final): split every mixed module into a pure transform (data in, data out) and a thin read path that stays with state.rs's load family. No behavior change; the existing unit tests must pass unmodified after L0; commit separately. Deliverable: a REDRAWN dependency graph in docs/selfhost-map.md listing the post-extraction modules and their true dependency order. Batch composition below is provisional until L0 lands; the graph decides the final order.
- L1 (generate pure transforms): provisionally convert, ml, diagnostics plus the extracted transform halves of classify, context, navigation, hover. Leaves first per the redrawn graph. Per-module prompts under selfhost/lsp/, per-module crates, established path-dep composition.
- L2 (generate the read-only shell + swap + extension): lsp_state_io covering the load family (fs reads inside the shell, strict-parse failures byte-pinned); backend.rs and lib.rs collapse to dispatch into generated crates; delete resulting pure re-export adapters; extension work below.

## Oracle: external by construction, never self-graded

In-crate unit tests move with a module during generation, so they cannot be the oracle by themselves. Protocol:

1. BEFORE L1, the hand-written unit test corpora of every target module are snapshotted into selfhost/equivalence/tests/lsp_<module>.rs (one file per module, copied from the hand-written tests, adapted only in import paths). This snapshot is the frozen oracle; it is never regenerated and never edited during the wave except for sanctioned bridging (naming-divergence equivalence classes, recorded per module as in prior waves).
2. A generated module passes when the frozen oracle file compiles against the GENERATED crate and passes, regardless of what tests the generated crate carries internally.
3. integration.rs plus the new never-writes-state test run against the final swapped binary in L2.
4. Recorded gap, unchanged: LSP protocol-level JSON-RPC payloads are not byte-pinned anywhere; backend.rs staying hand-written owns that surface; candidate future conformance extension.

## The stale-cache writer: a hypothesis to verify, not a fact

The two observed journal/map rewrites cannot have come from the current napl-lsp (no write path exists). The suspected writer is the previously installed TS-era extension whose bundled language server carried its own state cache; this is a HYPOTHESIS: the current apps/vscode also reports 0.1.0, so version alone distinguishes nothing. L2 includes a verification task before the fix is declared: identify the installed extension's package contents (installed VSIX on this machine), locate the TS server write path in git history (ts-final tag), and record the finding in the checkpoint. The remediation is the same either way: install the new thin client, uninstall the old extension, pin the invariant below. If the verification exonerates the old extension, the invariant still ships and the incident stays open in the backlog.

## The never-writes-state invariant test (L2, precise spec)

- Spawns the SHIPPING `napl lsp` binary over stdio (never in-process calls) against a harness-built fixture workspace; snapshot is taken only after fixture setup completes.
- Snapshot = recursive manifest of the entire .napl/ tree, no exclusions: relative path, byte hash, permissions, symlink target, directory membership.
- Session exercises: didOpen, didChange, didSave, didClose, hover, definition, references, CodeLens, diagnostics pull, and a watcher-triggering external file touch, with a settling barrier after watcher processing.
- Asserts: post-session manifest byte-identical to pre-session; the server process is still alive; every request returned a valid response (so a dead server cannot pass by doing nothing).

## Extension work (L2)

apps/vscode finished per the standing rules (build.mjs converted to TS), packaged, installed over the old extension, old one uninstalled and its identity recorded per the verification task. The vscode docs page can ride along or follow in the vscode-docs slice.

## Gates (every batch)

Conformance 48/48 byte-identical (CLI must not regress), cargo test --workspace + clippy clean, frozen-oracle equivalence files green per generated module, napl status all-clean with empty escape-hatch list, crates 0444, journal/map consistent; L2 adds the never-writes-state test from the shipping binary.

## Estimate

L0 one mechanical commit; L1 approximately 7 gens; L2 one gen plus swap plus extension. Two napl-gen agent campaigns (L1, L2) after the L0 refactor, each with a two-stage watchdog. Then full fixpoint, then the rust-final checklist.

## Review round 1 dispositions

1. Classification not credible (HIGH): fixed, L0 extraction step with post-extraction graph as the batch authority; the rev 1 batch list demoted to provisional.
2. Self-grading oracle (HIGH): fixed, frozen external snapshot of hand-written test corpora in the equivalence harness, never regenerated.
3. Stale-cache attribution unverified (HIGH): fixed, downgraded to hypothesis with a concrete verification task and honest fallback.
4. Never-writes-state underspecified (MEDIUM): fixed, full spec above (real binary, complete manifest, full session, settling barrier, liveness assertions).
5. Batch order not a real dependency order (noted): fixed, order decided by the L0 redrawn graph.
