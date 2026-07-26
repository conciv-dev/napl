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

## Git workflow

- Branch: `advisor/004-fixtures-as-data`
- Commit style: `site: fixtures served as static data (plan 004)`
- Do NOT push or open a PR unless the operator instructed it.

## Steps

### Step 1: Move the data

`git mv apps/site/src/fixtures/modules apps/site/public/fixtures/modules` and
`git mv apps/site/src/fixtures/rendered-docs apps/site/public/fixtures/rendered-docs`.
Keep `showcase-index.json` in `src/fixtures/` (still eagerly imported).
Update `scripts/build-fixtures.ts` output dir to the new location (find the
write path; the script is Node-only).

**Verify**: `ls apps/site/public/fixtures/modules | wc -l` → 63.

### Step 2: Rewrite the loaders as fetches

In `lib/fixtures.ts`, replace the glob with:
validate `name` against the known index (`showcaseIndex.some(e => e.module === name)`;
on miss keep the exact error `unknown fixture module: ${name}`), then
`fetch('/fixtures/modules/' + name + '.json')`, check `response.ok` (non-ok →
`throw new Error('fixture fetch failed: ' + name)`), and return
`await response.json() as ShowcaseModule`. Same treatment in
`lib/rendered-doc/fixtures.ts` for its 4 files. Preserve the exported
function signatures EXACTLY (callers must not change).

Note the SSR nuance: these loaders now run only where a fetch can resolve.
`useSuspenseQuery` executes during SSR too. Because plan 002 put every
interactive consumer behind `ClientOnly`, SSR should no longer reach these
loaders. If typecheck/build reveals a server-side caller (the hero server fn),
give the server path its own file-read implementation inside the server fn
(Node `readFile` from `public/fixtures` at prerender time) rather than making
the shared loader isomorphic.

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
- [ ] Client and worker dist sizes decreased; deltas in commit message
- [ ] `plans/README.md` updated

## STOP conditions

- The hero/prerender path cannot read `public/fixtures` at build time — report
  how the prerender context resolves assets instead of inlining fixture JSON
  back into the module graph.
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
