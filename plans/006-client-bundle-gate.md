# Plan 006: Extend the bundle-size gate to the client dist

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat fa042ce..HEAD -- packages/bundle-size .github/workflows/site.yml`
> On in-scope drift, compare "Current state" excerpts; mismatch = STOP.

## Status

- **Priority**: P2
- **Effort**: S-M
- **Risk**: LOW
- **Depends on**: 002, 003, 004 (land the wins first so the baseline this
  gate locks in is the improved one)
- **Category**: dx
- **Planned at**: commit `fa042ce`, 2026-07-26

## Why this matters

The repo's bundle gate measures ONLY the Cloudflare worker (server) bundle
against the 3 MiB gzip limit. The client dist (24M raw, 581 JS files before
plans 002-004) is entirely ungated: the shiki catalog regression, fixture-as-JS
chunks, and any future heavy dependency can land with zero signal. Plans
002-004 buy large reductions; this plan makes them permanent by measuring the
client dist and failing CI on regression past a budget.

## Current state

- `packages/bundle-size/src/measure.ts:13-16` — `WORKER_LIMIT_KIB = 3 * 1024`;
  the worker measurement runs `wrangler deploy --dry-run` over
  `apps/site/dist/server` (`:115-142`). `measureSizes` (`:55`) diffs only
  `packages/*/dist`. Nothing reads `apps/site/dist/client`.
- `packages/bundle-size/src/measure.ts:154` — the over-budget remedy text
  (it already prescribes the ClientOnly+lazy pattern; keep its style for the
  client-side message).
- `.github/workflows/site.yml:55` — wires the bundle-size CLI as a CI gate.
- The tool was copied from the aidx monorepo pattern
  (`~/Public/web/aidx/packages/bundle-size`) — consult it if the CLI shape is
  unclear, but the napl copy is the source of truth here.
- Repo conventions: TypeScript only, zero comments, named exports, no em
  dashes; package scripts allowlist means new entry points hang off the
  existing `build`/`test`/`lint`/`typecheck` scripts, not new script names.

## Commands you will need

| Purpose   | Command (repo root)                          | Expected |
|-----------|----------------------------------------------|----------|
| Typecheck | `pnpm --filter bundle-size typecheck`        | exit 0   |
| Tool tests | `pnpm --filter bundle-size test`            | all pass |
| Site build | `pnpm --filter site build`                  | exit 0   |
| Run the gate locally | `pnpm exec napl-bundle-size` (the package bin, source-run; CI adds `--output bundle-size.json --baseline bundle-size-baseline.json` at `.github/workflows/site.yml:55` — both flags optional locally) | report incl. client section |

## Scope

**In scope**:
- `packages/bundle-size/src/measure.ts` (client measurement)
- `packages/bundle-size/src/cli.ts` (report + exit code)
- `packages/bundle-size/tests/*` (new cases; the dir is `tests`, plural)
- The budget constant and a checked-in baseline if the tool already has a
  baseline mechanism (read `src/` first; do not invent a new storage format
  if one exists)

**Out of scope**:
- The worker gate semantics and its 3 MiB limit.
- `.github/workflows/site.yml` (the same CLI invocation picks up the new
  measurement; only touch it if the CLI needs a new flag — prefer no flag).
- Any apps/site source.

## Handoff (no git)

Repository policy (AGENTS.md): executors NEVER stage or commit — the
orchestrator verifies and commits with explicit-path staging. Do not run
`git add`, `git commit`, `git stash`, `git checkout`, `git reset`, or
`git clean`. Leave all changes in the working tree and list every
changed/created/deleted path in your final report, together with the
verification outputs and the budget numbers this plan asks for.

## Steps

### Step 1: Measure the client dist

In `measure.ts`, add a client measurement. The metric is explicitly CLIENT
JAVASCRIPT TOTAL (name it that in the report — not "total client dist"):
total bytes (raw and gzip) across every `*.js` under `apps/site/dist/client`
RECURSIVELY (not just `assets/`), plus the top-10 largest chunks by gzip
size. CSS/WASM/static assets are deliberately excluded from this budget.
Gzip via Node `zlib.gzipSync` per file (matching however the worker path
computes gzip — read it first and reuse the helper if one exists).

**Verify**: `pnpm --filter bundle-size test` (existing tests still pass) and a
local run prints the client section with plausible numbers after
`pnpm --filter site build`.

### Step 2: Budget + failure mode

Add `CLIENT_TOTAL_LIMIT_KIB` set to the measured post-plans-002-004 total
plus ~15% headroom (compute at execution time; record the number in the
commit message). Exceeding it exits 1 with a remedy message in the style of
`formatWorkerOverBudget` naming the top offending chunks.

**Verify**: temporarily set the limit below the current total → CLI exits 1
with the message; restore the real limit → exits 0. Show both runs.

### Step 3: Tests

Testable seam (decided — do not invent another): mirror the existing worker
architecture. `measure.ts` already exports pure functions
(`workerIsOverBudget`, `formatWorkerOverBudget`) that `cli.ts` merely wires
up; add the client equivalents as PURE EXPORTED functions in `measure.ts`
(e.g. measurement-from-directory, over-budget predicate, over-budget
formatter) and test THOSE directly, exactly like the existing tests exercise
the worker pair. `cli.ts` stays a thin top-level wiring file with no test of
its own — do not extract a `run()` harness or spawn the bin in tests.

Model after the existing tests in `packages/bundle-size/tests/`. New cases:
client section renders with top-N chunks sorted desc; the over-budget
predicate returns true past the limit (and the CLI wires it to exit 1 —
verified manually in Step 2); missing `dist/client` (site not built)
produces the same explicit error style the worker path uses for missing dist.

**Verify**: `pnpm --filter bundle-size test` → all pass including new cases.

## Test plan

Covered in Step 3. No site changes, so no e2e implications.

## Done criteria

- [ ] Gate reports client total (raw + gzip) and top-10 chunks
- [ ] Over-budget client dist fails the CLI with exit 1 and a named-chunks remedy message
- [ ] Budget constant reflects post-002/003/004 reality + ~15% headroom, recorded in commit message
- [ ] `pnpm --filter bundle-size test` and `typecheck` exit 0
- [ ] `pnpm exec fallow audit --changed-since main --format json` → nothing flagged INTRODUCED
- [ ] CI workflow unchanged (or a one-line change at `.github/workflows/site.yml:55` if unavoidable, explained in the commit)
- [ ] `plans/README.md` updated

## STOP conditions

- Plans 002-004 have not landed (check `plans/README.md` status) — the budget
  would freeze the bloated baseline; report instead of guessing a number.
- The CLI's report format is consumed by CI summary tooling that a new
  section breaks (check for a parser in `.github/workflows/` or
  `packages/bundle-size/src`) — report the consumer.
- `dist/client` layout differs from `assets/*.js` (Vite 8 layout change) —
  report the actual layout.

## Maintenance notes

- When a legitimate feature raises the client total past the budget, the
  budget change must be a reviewed, deliberate commit — that is the point.
- Follow-up deferred: per-chunk budgets (e.g. landing-critical entry < N KB)
  once the split (plan 005) stabilizes chunk identity.
