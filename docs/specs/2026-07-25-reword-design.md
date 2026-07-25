# napl reword: the sanctioned fast path for meaning-preserving prompt edits

Date: 2026-07-25. Status: rev 1, brainstormed with the maintainer (decisions recorded below), awaiting adversarial review. Prompts-only feature: the implementation deliverable is a bundle of .napl modules plus conformance scenarios; no hand-written production code.

## Problem

Editing a prompt makes its module prompt-stale, and the only path back to clean is a full gen: a coding-agent session plus derivations, minutes per module, strictly serial. For meaning-preserving edits (punctuation, typos, rewording) this is hours of machinery to prove nothing changed. The em-dash corpus pass (about 50 modules) made the cost concrete.

## Decisions (maintainer, 2026-07-25)

1. Trust model: a mechanical whitespace-only tier (zero LLM) plus an LLM judge for everything else. The originally floated punctuation-whitelist tier was cut as semantic-by-fiat; an adaptive-context judge was cut for its silent under-escalation failure mode.
2. Judge context: every judge-eligible hunk always carries its attribution slice (the generated-code lines those prompt lines own). The judge validates "does the owned code still satisfy the new wording", not prose-vs-prose.
3. Audit debt is advisory: accepted rewords leave the module in a visible `reworded` status until a real audit gen re-proves them; nothing blocks on it.
4. Batch-first UX: edit any number of prompts, one command sweeps them.
5. The condensed diff bundle is a shared artifact: reword consumes it, and full gen's agent task is enriched by it (phase 2).

## Architecture: the module bundle (all generated, rust target)

1. `reword_diff` (pure; deps: text_diff, gen_prompt_diff): input, the prompt-stale set with old/new prompt bodies and attribution; output, the condensed bundle: per-module hunks (before/after, line ranges), each hunk's attribution slice, and a chunking plan (5 to 10 hunks per judge call, token-estimated, small on purpose: judge attention beats call-count economics).
2. `reword_classify` (pure): the gatekeeper. Frontmatter-touching hunks (module, deps, targets, tests, crate_name) auto-reject: structural, never cosmetic. Whitespace-only hunks auto-accept mechanically. Everything else judge-eligible. Also parses per-hunk judge verdicts (strict schema) and resolves per-module outcomes: a module is accepted only when every one of its hunks is accepted; mixed batches resolve per module, one rejection never sinks the batch.
3. `reword_prompt` (pure): renders the byte-pinned judge task text from a bundle chunk (the `prompts` module pattern). The task instructs verdict-per-hunk with a pinned output schema and a default-to-reject instruction under uncertainty.
4. `reword_io` (generated I/O shell): `napl reword [module...]`; no arguments sweeps every prompt-stale module. Assembles via the cores, runs judge calls through the agent adapter seam, applies accepted modules atomically per module: promptHash and prompts-at-gen refresh, journal entry mode `"reword"` carrying the diff, the verdict, and a batchId, honest mapl note. Rejected or errored modules stay prompt-stale with the judge's reason surfaced. Ends with a per-module verdict table.

Judge engine: claude-anchored through the same seam as the IR/attribution derivations (the derivations-through-adapter backlog item lifts both together).

## Status and audit

No new map.json field (shape-changing regens of widely-constructed schemas cascade; the Frontmatter+field finding). `reworded` is DERIVED from provenance: a module whose latest journal entry is a reword with no later gen renders as `reworded` (info-class, not an error). `statusclass_render` and `lsp_classify` regen with the new class; `napl status` and the LSP show it.

`napl audit [module...]` (no arguments: all `reworded` modules) runs the existing force-gen machinery with an ASSERTED expected-no-op: zero source patches required, any patch is a loud failure that leaves the module flagged for investigation. The audit gen's journal entry clears `reworded` by derivation. Advisory: visible debt, never a gate. Release-prep MAY choose to sweep it; not required by this design.

## Phase 2: smarter diffs for gen itself

The same condensed bundle upgrades the full gen path: incremental gen's agent task currently carries the prompt diff; enriched, it carries the hunks WITH their attribution slices, so the coding agent sees exactly which owned regions each changed sentence governs. This is a task-rendering change inside the existing gen machinery (gen_prompt_diff composition), not a new pipeline, and ships as its own slice after reword lands: same artifact, second consumer.

## Failure honesty

- A lying judge (accepts a semantic change) is caught by the next audit or any future gen of that module producing patches: the expected-no-op assertion fails loudly. The window is visible the whole time as `reworded` status.
- No override flag exists. Judge rejection means run gen. Rejection wording is surfaced verbatim.
- The no-op rule's spirit holds: every accepted reword writes a mapl note recording that the machine judged the edit cosmetic and why.

## Conformance (fake-agent judge stub)

New scenarios: accept flow (single and batch), reject flow with reason surfaced, mixed batch resolving per module, frontmatter auto-reject, whitespace mechanical tier with zero LLM calls, `reworded` status render, audit clearing the flag, audit catching a lying judge (stub accepts, forced gen patches, loud failure), reword on a non-stale module (no-op error), chunking boundary behavior. Existing goldens: zero-delta rule; any diff halts.

## Non-goals

No prompt moves (location-free identity already makes them free). No semantic-change fast path of any kind. No judge configurability beyond the adapter seam. No CI gate on `reworded` (advisory by decision 3).

## Sequencing

Adversarial review chain now; implementation slots into the queue as a prompt-only slice (candidate order: after the vscode migration or alongside it in the toolchain lane; before tests-removal, which will interact with prompts-at-gen semantics). Phase 2 (gen task enrichment) is its own follow-up slice.
