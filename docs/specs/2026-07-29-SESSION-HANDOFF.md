# Session handoff, 2026-07-29 (evening, supersedes the morning handoff)

Repo `~/Public/web/human-language`, branch `relax-module-name-nonempty`. Everything
is committed; the branch tip carries the authored Phase 1 amendment.

## Read first

- `docs/specs/2026-07-29-bidirectional-references-pivot.md`, the product decision.
- `docs/specs/2026-07-29-references-first-plan.md`, THE PLAN (supersedes the
  epistemic-core plan in full).
- Memory: `napl-bidirectional-truth`, `spike-cost-approval-rule`,
  `intent-gate-blocks-edits`.

## What happened today

- Slice 1 shipped: module names relaxed to any non-empty string, contract 3, all
  four modules regenerated through add/commit, 778 tests green, todo-app validates.
- The edit/write idea went through the epistemic-core plan, spike S11 (causal
  ablation works at toy scale, n=5 k=3 region-scoped geometry), an adversarial
  review cycle (passed after fixes), and then THE PIVOT: the user redefined the
  product as bidirectional best-effort references. No single source of truth,
  markdown and src both truth, hand edits legal and tracked, deterministic capture
  tools, LSP squigglies on stale references, all semantics demoted to opt-in lint.
- The references-first plan was written by a fable agent and committed. Phases 1-4
  are the deterministic product; Phase 5 lint; Phase 6 optional causal audit gated
  by its own scale probe.
- The Phase 1 amendment is AUTHORED on the branch tip: reference directions,
  compiler-recorded provenance, both-ends staleness including working-tree drift,
  six ::: test cases, spliced into the attribution section of crates/napl/napl.napl.
  napl status parses it; all four modules read pending as expected.
- Token discipline rule (in memory, binding): state estimated call counts before
  any spike or fan-out, explicit approval, one heavy experiment at a time. Three
  parallel spikes earlier today exhausted the user's weekly budget; do not repeat.

## Next action (Phase 1 regen)

Dispatch ONE opus napl-gen agent (~150-250k tokens, get user approval with the
number) to regenerate the napl module (and the other three if the amendment
re-keys them) through the guarded add/commit path, implementing the reference
record per the amendment. Done means: napl status green, attribution fresh, full
battery green, the six new test cases pinned, todo-app still validates.
Warn the agent about the intent-gate hook (run pnpm dlx @tanstack/intent@latest
load fallow#fallow once if Write is blocked) and that crates/napl/tests/** is a
hand-maintained seam outside owned globs.

## Parked

- Spikes S12 (contradiction screen, round 4 of 5 done) and S13 (conditional
  survival, harness built) died on the session limit; their numbers only refine
  lint-tier defaults (k=3 conservative holds). Resume report-only if cheap, else
  leave; they block nothing.
- Phase 6 scale probe (does ablation discriminate on a 600-line prompt, ~100
  generations) gates only the optional audit tier.
- docs/superpowers/ holds a stray design doc from another session, untracked,
  not part of this work.

## Standing rules

Fable orchestrates and verifies, authors .napl prompts and spec docs; opus
subagents do all code and regeneration through add/commit; fable-model agents
author plans and reviews; agents never run git; no comments, em dashes, or emoji
in product artifacts; confirm before destructive actions; state costs before
launching agents.
