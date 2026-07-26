# Plan 004: Serve showcase fixtures as data, not compiled JS chunks

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat fa042ce..HEAD -- apps/site/src/lib/fixtures.ts apps/site/src/lib/rendered-doc/fixtures.ts apps/site/src/fixtures apps/site/src/routes/index.tsx`
> On any in-scope drift, compare "Current state" excerpts; mismatch = STOP.

## Status

- **Priority**: P1
- **Effort**: M
- **Risk**: MED (touches the load path of playground, showcase, napl-example,
  rendered-doc, and the prerendered hero)
- **Depends on**: 002 (ClientOnly playground) — recommended first so the server
  graph is already clean and this plan's server-side criterion is unambiguous
- **Category**: perf
- **Planned at**: commit `fa042ce`, 2026-07-26

## Why this matters

~7M of checked-in fixture JSON is compiled into JavaScript chunks via
`import.meta.glob` and shipped BOTH to the browser and into the Cloudflare
worker graph: `cmd_gen_io.json` alone becomes a 624K client chunk plus a 636K
server chunk. As JS, each fixture pays module-parse cost, cannot be cached as
a static asset, and counts toward the worker's hard 3 MiB gzip limit. Serving
fixtures as static JSON assets fetched at runtime removes ~24 chunks from the
worker graph and turns fixture loads into cacheable data requests. The
in-progress store migration will regenerate all fixture content soon, so the
loader seam done now pays off immediately after.

## Current state

- `apps/site/src/lib/fixtures.ts:79-90`:

  ```ts
  export const showcaseIndex = indexData as ShowcaseIndexEntry[]   // line 79; eager static import from line 2

  const moduleFiles = import.meta.glob<{default: ShowcaseModule}>('../fixtures/modules/*.json')

  export async function loadShowcaseModule(name: string): Promise<ShowcaseModule> {
    const loader = moduleFiles[`../fixtures/modules/${name}.json`]
    if (!loader) {
      throw new Error(`unknown fixture module: ${name}`)
    }
    const loaded = await loader()
    return loaded.default
  }
  ```

- `apps/site/src/lib/rendered-doc/fixtures.ts:3` — same `import.meta.glob`
  pattern over `../../fixtures/rendered-docs/*.json` (4 files, ≤148K each).
- Data: `apps/site/src/fixtures/modules/` = 63 JSON files (~7M total);
  `showcase-index.json` (~16K, eagerly imported); `fixtures/rendered-docs/` =
  4 JSON files.
- Consumers of `loadShowcaseModule` (all go through TanStack Query, so the
  async boundary already exists — this is why the change is tractable):
  - `apps/site/src/components/playground/napl-playground.tsx:19-24`
    (`useSuspenseQuery({queryKey: ['showcase-module', module], queryFn: () => loadShowcaseModule(module), staleTime: Infinity})`)
  - `apps/site/src/components/napl-example/napl-example-impl.tsx:3`
  - `apps/site/src/components/showcase/*` (grep `loadShowcaseModule`)
- `apps/site/src/routes/index.tsx:6` — the hero uses a server fn over fixture
  data for the prerendered landing; whatever it imports must keep working at
  prerender time (build-time Node context CAN read files; the browser fetch
  path is for the client).
- Error-handling convention: bare string errors via `throw new Error(...)`
  as shown above — match it.
- Vite serves `public/` files verbatim at the site root; TanStack Start on
  Cloudflare serves `dist/client` assets statically. JSON under
  `apps/site/public/fixtures/...` becomes fetchable at `/fixtures/...`.

## Suggested executor toolkit

MANDATORY per AGENTS.md: run `pnpm dlx @tanstack/intent@latest list` from the
repo root and load before editing:
- `@tanstack/start-client-core#start-core/execution-model` — server/client
  boundary rules; if a server-side read path is needed (Step 2 nuance), use
  `createServerFn`/`createServerOnlyFn` from the skill, never module-level
  environment branching.
- `@tanstack/start-client-core#start-core/deployment` — Cloudflare Workers
  hosting + static prerendering; the repo's vite.config.ts matches this
  skill's documented plugin order (`cloudflare({viteEnvironment:{name:'ssr'}})`
  before `tanstackStart()`), do not reorder it.
Use only library mechanisms for data loading (TanStack Query is already the
boundary; keep `useSuspenseQuery` exactly as-is and change only what the
queryFn calls).

## Commands you will need

| Purpose   | Command (repo root)                          | Expected |
|-----------|----------------------------------------------|----------|
| Typecheck | `pnpm --filter site typecheck`               | exit 0   |
| Build     | `pnpm --filter site build`                   | exit 0   |
| Tests     | `pnpm --filter site test`                    | all pass |
| Server graph | `ls apps/site/dist/server/assets \| grep -E 'cmd_\|schemas_\|lsp_'` | NO output after this plan |
| Client graph | `ls apps/site/dist/client/assets \| grep cmd_gen_io` | NO output |

## Scope

**In scope**:
- `apps/site/src/lib/fixtures.ts`, `apps/site/src/lib/rendered-doc/fixtures.ts`
- Physical move of `apps/site/src/fixtures/**` to `apps/site/public/fixtures/**`
  (git mv; content byte-identical)
- `apps/site/scripts/build-fixtures.ts` — update its OUTPUT path only
- `apps/site/src/routes/index.tsx` hero server fn IF it imports fixture files
  directly (read it first)
- `apps/site/test/fixtures.test.ts` — path updates only

**Out of scope**:
- Fixture CONTENT — byte-identical move; the store migration regenerates
  content separately.
- The `ShowcaseModule` type and its consumers' props.
- `showcase-index.json` MAY stay an eager import in this plan (it is 16K);
  moving it behind a route loader is noted in maintenance, not required here.
- Query keys / staleTime semantics.

## Handoff (no git)

Repository policy (AGENTS.md): executors NEVER stage or commit — the
orchestrator verifies and commits with explicit-path staging. Do not run
`git add`, `git commit`, `git stash`, `git checkout`, `git reset`, or
`git clean`. Leave all changes in the working tree and list every
changed/created/deleted path in your final report, together with the
verification outputs and before/after numbers this plan asks for.

## Steps

### Step 1: Move the data

Move `apps/site/src/fixtures/modules/*` to `apps/site/public/fixtures/modules/`
and `apps/site/src/fixtures/rendered-docs/*` to
`apps/site/public/fixtures/rendered-docs/` with plain `mv` (you do not run
git commands; the orchestrator stages the moves). Two exceptions stay in
`src/fixtures/`: `showcase-index.json` (still eagerly imported) and
`modules/greeting.json` (the hero server fn imports it directly — see
Step 2; ALSO copy it to `public/fixtures/modules/` so the client path works).
Update `scripts/build-fixtures.ts` (writes at lines 478 and 495) to emit
module JSONs into `public/fixtures/modules/`, `showcase-index.json` into its
current `src/fixtures/` location, and `greeting.json` into BOTH locations.

**Verify**: `ls apps/site/public/fixtures/modules | wc -l` → 63; `ls apps/site/src/fixtures/modules` → only `greeting.json`.

### Step 2: Rewrite the loaders as fetches

In `lib/fixtures.ts`, replace the glob with:
validate `name` against the known index (`showcaseIndex.some(e => e.module === name)`;
on miss keep the exact error `unknown fixture module: ${name}`), then
`fetch('/fixtures/modules/' + name + '.json')`, check `response.ok` (non-ok →
`throw new Error('fixture fetch failed: ' + name)`), then validate the JSON
at runtime before returning. NEVER `as ShowcaseModule` — `as` escapes are
banned repo-wide. Write a type guard (e.g.
`isShowcaseModule(value: unknown): value is ShowcaseModule`) that narrows by
checking the fields consumers actually read (`module`, `prompt`, `files`,
`maplFile`, `maplContent` — confirm the full list against the type at
`lib/fixtures.ts:4-77`); guard failure →
`throw new Error('invalid fixture module: ' + name)`. Preserve the exported
function signatures EXACTLY (callers must not change).

`lib/rendered-doc/fixtures.ts`: the index, `isRenderedDocSlug`, and
`defaultRenderedDocSlug` are currently DERIVED from the glob keys — replace
that derivation with the explicit slug allowlist, which is exactly these
four (the files in `fixtures/rendered-docs/`):
`['clock-fmt', 'directive-demo', 'hash', 'lsp-hover-render']`. The loader
validates the slug against that array (unknown →
`throw new Error('unknown rendered doc: ' + slug)`), fetches
`/fixtures/rendered-docs/<slug>.json`, and runtime-validates like above
(guard for `RenderedDocFixture`). Never build a fetch URL from an
unvalidated string.

Hero server fn RESOLUTION (verified: `routes/index.tsx:6-12` calls
`loadShowcaseModule('greeting')` inside `createServerFn` — a real
server-side caller, both at prerender and at runtime in the worker, which
cannot read disk or fetch relative URLs): the hero does NOT use the fetch
loader. Change `loadHero` to import its single fixture directly:
`const {default: greeting} = await import('@/fixtures/modules/greeting.json')`
stays valid because `greeting.json` (11.8K) is the ONE module file that also
remains in `src/fixtures/modules/` (see Step 1). The public copy still
exists for the client showcase path; `scripts/build-fixtures.ts` writes both
from the same source, so the duplicate cannot drift.

**Verify**: `pnpm --filter site typecheck` → exit 0; `grep -n "import.meta.glob" apps/site/src/lib` → no matches.

### Step 3: Build and verify graphs

**Verify**: build exits 0; the Server-graph and Client-graph checks above →
no output; `du -sh apps/site/dist/client apps/site/dist/server` recorded
before/after in the commit message. Prerendered hero HTML still contains the
fixture-derived text (grep the built index HTML for a known hero string).

### Step 4: Tests

Update `apps/site/test/fixtures.test.ts` paths (it reads fixture files from
disk; point it at `public/fixtures`). Run the full suite.

**Verify**: `pnpm --filter site test` → all pass, including every e2e that
drives the playground/showcase (they exercise the new fetch path end to end).

## Test plan

- Existing e2e suites are the primary gate (playground, showcase, rendered-doc
  journeys all load fixtures through the changed path).
- Add ONE new unit test next to the existing pattern in
  `apps/site/test/fixtures.test.ts`: `loadShowcaseModule('nonexistent')`
  rejects with `unknown fixture module: nonexistent` (pins the validation
  path so a bad module name never produces a raw fetch 404 surprise).

## Done criteria

- [ ] `ls apps/site/dist/server/assets | grep -E 'cmd_|schemas_|lsp_'` → empty
- [ ] `ls apps/site/dist/client/assets | grep cmd_gen_io` → empty
- [ ] 63 module JSONs + 4 rendered-doc JSONs served from `public/fixtures/`
- [ ] `pnpm --filter site test` exits 0 (incl. the new rejection test)
- [ ] Prerendered hero HTML unchanged (fixture-derived text present)
- [ ] Client and worker dist sizes decreased; deltas in the final report
- [ ] `pnpm exec fallow audit --changed-since main --format json` → nothing flagged INTRODUCED
- [ ] Screenshots at 1440x900 AND 1280x720 in BOTH themes for: landing hero, showcase/playground page, one rendered-doc page — each actually inspected and listed in the report
- [ ] `plans/README.md` updated

## STOP conditions

- Anything beyond `greeting.json` turns out to have a server-side caller
  (grep `loadShowcaseModule`/`loadRenderedDoc` under `src/server` and
  `src/routes` first) — report the caller; do not inline more fixtures into
  the module graph and do not make the shared loader isomorphic.
- Any consumer relies on the fixture being a synchronous import (no query
  boundary) — list the call sites; do not convert them to fire-and-forget.
- Cloudflare/wrangler config rejects >1M static assets or the deploy layout
  changes (`wrangler.jsonc` assets config) — report before restructuring.
- Heavy uncommitted churn under `src/` or `rust/` — concurrent campaign; hands off.

## Maintenance notes

- After the store migration lands, `scripts/build-fixtures.ts` regenerates
  into `public/fixtures/` — the loader seam is unchanged by that.
- Follow-up (deferred): move `showcase-index.json` behind a route loader
  (audit finding ARCH-07) and drop the last eager fixture import.
- Reviewer: confirm fetch responses carry long-lived cache headers on deploy
  (Cloudflare default asset caching applies; content-hash in filenames does
  NOT apply to public/ files — if cache-busting is needed, note it as its own
  follow-up rather than blocking this plan).
