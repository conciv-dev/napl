# Plan 002: Keep the playground out of the Cloudflare worker bundle with ClientOnly

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat fa042ce..HEAD -- apps/site/src/components/playground apps/site/src/components/napl-example apps/site/src/components/mermaid.tsx`
> If any in-scope file changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S-M
- **Risk**: MED (must not regress the server-rendered hero fallback)
- **Depends on**: none (plan 001 may land before or after; import paths in
  excerpts may shift from `@/components/playground/static-editor` to
  `@napl-lang/editor` — that is expected drift, not a STOP)
- **Category**: perf
- **Planned at**: commit `fa042ce`, 2026-07-26

## Why this matters

The interactive playground is client-only by nature (CodeMirror, wasm, motion)
but is mounted with `LazyMount` + `Suspense` + `lazy()` WITHOUT `ClientOnly`,
so Vite compiles its whole import graph into the server (Cloudflare worker)
bundle: `apps/site/dist/server/assets/` contains `napl-motion-features-*.js`
(232K), `tutorial-playground-*.js` (292K), and 24 fixture JSON-as-JS chunks.
Cloudflare workers have a hard 3 MiB gzip limit and the repo's own bundle-size
gate watches it. The sibling `Mermaid` component demonstrates the correct
pattern in the same directory tree. SSR output must not change: the server
already renders only the static fallback.

## Current state

- `apps/site/src/components/playground/napl-playground.tsx:1-35` — the mount:

  ```tsx
  import {Suspense, lazy, type ReactElement, type ReactNode} from 'react'
  ...
  const NaplPlaygroundClient = lazy(() =>
    import('./napl-playground-impl').then((module) => ({default: module.NaplPlaygroundClient})),
  )
  ...
  return (
    <LazyMount className="block" dataAttributes={{'data-playground-mount': module}} fallback={resolvedFallback}>
      <Suspense fallback={resolvedFallback}>
        <PlaygroundData module={module} compact={compact} speed={speed} />
      </Suspense>
    </LazyMount>
  ```

  No `ClientOnly` anywhere in this file.

- `apps/site/src/components/mermaid.tsx:1-15` — the correct exemplar:

  ```tsx
  import {Suspense, lazy} from 'react'
  import {ClientOnly} from '@tanstack/react-router'

  const MermaidContent = lazy(() => import('./mermaid-content').then((module) => ({default: module.MermaidContent})))

  export function Mermaid({chart}: {chart: string}) {
    return (
      <ClientOnly>
        <Suspense>
          <MermaidContent chart={chart} />
        </Suspense>
      </ClientOnly>
    )
  ```

  Verified consequence: zero mermaid chunks exist in `dist/server/assets`.

- `apps/site/src/components/napl-example/napl-example-impl.tsx` — second mount
  of `NaplPlaygroundClient` (line 5 imports it from
  `@/components/playground/napl-playground-impl`); check whether its own mount
  path also lacks `ClientOnly` and treat it the same way.
- `apps/site/src/components/tutorial/tutorial-playground.tsx` — the tutorial
  playground chunk appears in the server bundle (292K), so its mount path also
  needs the same treatment.
- The SSR fallback rule (AGENTS.md): "SSR fallbacks must be pixel-equivalent
  to the hydrated component and generated from the same fixture data: one
  source of truth, zero layout shift, identical text." The fallbacks
  (`PlaygroundFallback` / `playground-static.tsx`) must keep rendering on the
  server. Only the INTERACTIVE impl subtree moves behind `ClientOnly`.
- TanStack Start execution model (from the loaded intent skill): "ALL code in
  TanStack Start is isomorphic by default — it runs in BOTH server and client
  bundles"; `<ClientOnly>` renders children on the client and the fallback on
  the server. `lazy()` alone does NOT exclude code from the server graph.

## Suggested executor toolkit

MANDATORY per AGENTS.md: run `pnpm dlx @tanstack/intent@latest list` from the
repo root and load `@tanstack/start-client-core#start-core/execution-model`
before editing. Its execution-control table is the authority for this plan:
`<ClientOnly>` renders children on the client and renders the FALLBACK on the
server; `lazy()` alone does not remove code from the server graph. Use only
the library primitives (`ClientOnly` from `@tanstack/react-router`); do not
hand-roll an isMounted/useEffect gate.

## Commands you will need

| Purpose   | Command (repo root)                          | Expected on success |
|-----------|----------------------------------------------|---------------------|
| Typecheck | `pnpm --filter site typecheck`               | exit 0              |
| Build     | `pnpm --filter site build`                   | exit 0              |
| Site tests | `pnpm --filter site test`                   | all pass            |
| Server-graph check | `ls apps/site/dist/server/assets \| grep -E 'napl-motion\|tutorial-playground\|cmd_gen_io'` | NO output after this plan |
| Worker gate | `pnpm exec napl-bundle-size` (the package's bin, source-run; CI invokes it with `--output`/`--baseline` flags at `.github/workflows/site.yml:55` — locally the bare command after a site build is enough) | exit 0, reports worker size |

## Scope

**In scope**:
- `apps/site/src/components/playground/napl-playground.tsx`
- `apps/site/src/components/napl-example/napl-example.tsx` and
  `napl-example-impl.tsx` (mount path only)
- `apps/site/src/components/tutorial/tutorial-playground.tsx` (becomes the
  mount) and `tutorial-playground-impl.tsx` (new file created by the Step 2
  split; content moved verbatim)

**Out of scope**:
- `playground-static.tsx`, `PlaygroundFallback`, and any fallback content —
  they MUST keep rendering server-side (SEO + pixel parity).
- `napl-playground-impl.tsx` internals, stores, wasm glue — no behavior edits.
- `mermaid.tsx` — already correct.
- The fixture loading path (`lib/fixtures.ts`) — plan 004 owns it. Note the
  fixture chunks may remain in the server graph until 004 lands IF something
  other than the playground impl imports them server-side; the done criterion
  for THIS plan is motion + tutorial-playground + playground impl chunks gone.

## Handoff (no git)

Repository policy (AGENTS.md): executors NEVER stage or commit — the
orchestrator verifies and commits with explicit-path staging. Do not run
`git add`, `git commit`, `git stash`, `git checkout`, `git reset`, or
`git clean`. Leave all changes in the working tree and list every
changed/created/deleted path in your final report, together with the
verification outputs and before/after numbers this plan asks for.

## Steps

### Step 1: Wrap the playground mount

In `napl-playground.tsx`, import `ClientOnly` from `@tanstack/react-router`
and restructure the return to mirror `mermaid.tsx`:
`LazyMount → ClientOnly (fallback={resolvedFallback}) → Suspense → PlaygroundData`.
Check the `ClientOnly` API for the fallback prop shape (in this
`@tanstack/react-router` version it accepts `fallback`); the server must
render `resolvedFallback`.

**Verify**: `pnpm --filter site typecheck` → exit 0.

### Step 2: napl-example mount + tutorial-playground module split

napl-example: `napl-example-impl.tsx` is already the lazy impl module; apply
the same ClientOnly restructure at its mount in `napl-example.tsx`
(fallback = the existing `NaplExampleFallback`).

tutorial-playground: wrapping the existing JSX in `ClientOnly` is NOT enough —
`components/tutorial/tutorial-playground.tsx` statically imports
`ReplayPlayground` and contains the interactive implementation inline, so the
whole graph stays in the server bundle without a lazy module boundary. Split
it:
1. Move the current file's entire body (the `TutorialPlayground` component
   and its imports) to a new
   `components/tutorial/tutorial-playground-impl.tsx`, unchanged.
2. Recreate `tutorial-playground.tsx` as the mount: it keeps exporting
   `TutorialPlayground` with the SAME props (`TutorialPlaygroundProps` moves
   or is re-exported so the route import at
   `routes/tutorial/$lessonId.tsx:34` does not change), and renders
   `ClientOnly` (fallback = `<TutorialPlaygroundStatic staticData={staticData} />`,
   the existing SSR fallback) around `Suspense` around a
   `lazy(() => import('./tutorial-playground-impl').then((module) => ({default: module.TutorialPlayground})))`
   mount, mirroring `mermaid.tsx`.

**Verify** (explicit list, not a grep heuristic — the mounts this plan owns
are exactly these three): `napl-playground.tsx`, `napl-example.tsx`, and
`tutorial-playground.tsx` each render their interactive impl behind
ClientOnly + Suspense + lazy(). Typecheck exits 0. The authoritative
completeness test is Step 3's per-module server-chunk assertions.

### Step 3: Rebuild and inspect the server graph

`pnpm --filter site build`, then list `apps/site/dist/server/assets`.

**Verify**: `ls apps/site/dist/server/assets | grep -E 'napl-motion|tutorial-playground'` → no output. Record before/after `du -sh apps/site/dist/server`.

### Step 4: Full suite + visual verification

`pnpm --filter site test`. The e2e suite includes hero-hydration and SSR
fallback parity tests; they are the gate that the server-rendered fallback
did not regress.

**Verify**: all tests pass, including `hero-hydration.it.test.ts` (it
deliberately delays the impl chunk and asserts the fallback box matches the
hydrated box).

## Test plan

No new tests required: `hero-hydration.it.test.ts` already pins the
fallback-to-hydrated transition, and `tutorial-lesson-journey.it.test.ts`
pins the tutorial playground. If Step 3's grep shows a chunk that persists,
that is diagnosis work, not a reason to weaken the criterion.

## Done criteria

- [ ] `pnpm --filter site build` exits 0
- [ ] `ls apps/site/dist/server/assets | grep -E 'napl-motion|tutorial-playground'` → empty
- [ ] `pnpm --filter site test` exits 0
- [ ] Server `du -sh apps/site/dist/server` decreased (record the delta in the final report)
- [ ] `pnpm exec fallow audit --changed-since main --format json` → nothing flagged INTRODUCED
- [ ] Screenshots at 1440x900 AND 1280x720 in BOTH themes for: landing hero, a docs page with a napl-example, one tutorial lesson — each actually inspected and listed in the report (curl/status codes are not UI evidence)
- [ ] No files outside the in-scope list modified
- [ ] `plans/README.md` status row updated

## STOP conditions

- `ClientOnly` in the installed `@tanstack/react-router` version has no
  fallback mechanism that can render `resolvedFallback` server-side — report
  the actual API instead of dropping the fallback.
- The hero-hydration e2e fails with a layout-shift assertion after the change.
- Removing the impl from the server graph breaks the prerender step
  (`vite.config.ts` has `prerender.enabled: true`) — report the prerender
  error verbatim.
- Heavy uncommitted churn under `src/` or `rust/` — concurrent toolchain
  campaign; never touch those paths.

## Maintenance notes (library-first addendum)

- TanStack Start also supports per-route `ssr: false` (selective SSR). That is
  the right tool for a WHOLE route that has no SSR content (candidate:
  `/replay-harness`), and wrong for the pages this plan touches (landing,
  docs, tutorial keep SSR fallbacks per the pixel-parity rule). If the
  maintainer confirms replay-harness stays public, a one-line `ssr: false` on
  that route is a cheaper cut than ClientOnly-wrapping its internals — note
  it, do not do it inside this plan.

## Maintenance notes

- Future interactive components must follow the mermaid/ClientOnly pattern;
  plan 006 adds a bundle gate that will catch regressions numerically.
- Reviewer: check that no `fallback` content was demoted (SEO text must still
  be in the prerendered HTML — view `dist/client/index.html` or the prerender
  output for the hero text).
- The remaining fixture chunks in the server graph are plan 004's target.
