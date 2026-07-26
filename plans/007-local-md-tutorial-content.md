# Plan 007: Spike @fumadocs/local-md as the tutorial content pipeline

> **Executor instructions**: This is a SPIKE with a go/no-go gate, then a
> conditional migration. Follow steps in order; the migration steps run ONLY
> if the gate passes. STOP conditions apply throughout. Update the status row
> in `plans/README.md` when done (DONE-GO, DONE-NO-GO with findings, or
> BLOCKED).
>
> **Drift check (run first)**: `git diff --stat fa042ce..HEAD -- apps/site/src/server apps/site/src/lib/tutorial-source.ts apps/site/src/lib/tutorial.ts apps/site/source.config.ts`
> Compare "Current state" excerpts against live code; plans 001/005 may have
> re-homed types — path drift from those plans is expected, semantic drift is
> a STOP.

## Status

- **Priority**: P2
- **Effort**: M (spike S, migration M)
- **Risk**: MED
- **Depends on**: none technically; if 005 stage E already ran, the files
  live in `packages/ui-kit-tutorial` — same steps, different paths
- **Category**: tech-debt
- **Planned at**: commit `da00ddf`, 2026-07-26

## Why this matters

The tutorial content pipeline is hand-rolled: `server/tutorial-content.ts`
(~223 LOC) reads lesson markdown from real files behind custom TanStack Start
server fns. `@fumadocs/local-md` is the first-party library for exactly this:
a bundleless, runtime content source with schema validation, a documented
TanStack Start serialization pattern, and Vite hot-reload watchers. The
maintainer's standing rule is use-the-library-never-hand-roll. If the fit
check passes, ~200 LOC of bespoke server plumbing is replaced by a maintained
dependency, and content stops needing the fumadocs-mdx build step for the
tutorial collection.

## Current state

- `apps/site/src/server/tutorial-content.ts` — the hand-rolled server fn
  layer: reads lesson files, parses frontmatter against the repo schema,
  eager-imports `content/tutorial/registry.json` (line 11).
- `apps/site/src/lib/tutorial-schema.ts` — zod schema for lesson frontmatter;
  ALSO imported by `source.config.ts` (build-time) — any change must keep
  both consumers working.
- `apps/site/src/lib/tutorial-source.ts`, `lib/tutorial.ts` — client/shared
  tutorial source helpers.
- `apps/site/src/lib/state-codecs/progress-registry.ts:1` — eager-imports
  `content/tutorial/registry.json` too.
- Tutorial content: `apps/site/content/tutorial/01-*.mdx ... 12-*.mdx` + `registry.json`.
- Docs collection (`content/docs`) stays on fumadocs-mdx — OUT of scope here.

Documented @fumadocs/local-md surface (from fumadocs.dev/docs/integrations/content/local-md, read 2026-07-26):
- `localMd({dir, frontmatterSchema?, metaSchema?})` — source instance;
  `frontmatterSchema: pageSchema.extend({...})` supports custom zod schemas.
- `dynamicLoader(docs.dynamicSource(), {baseUrl})` — runtime loader;
  `loader(await docs.staticSource(), {baseUrl})` — one-time snapshot.
- TanStack Start non-RSC pattern: `createServerFn()` handler calls
  `page.data.load()` then `.serialize()`; client renders via
  `rendererFromSerialized(render)` (memoized) and `.renderSync(mdxComponents)`.
- Dev hot reload: `watchWithVite(docs)` / `localContentPlugin()` from
  `@fumadocs/local-md/dev/vite`, gated by `import.meta.env.DEV`.
- Peer dependency: `shiki`. Bundleless: no `collections/server` virtual
  module for this collection.
- Data-access differences vs fumadocs-mdx: `page.data.frontmatter.property`,
  `page.data.content` (no `getText()`), `await page.data.load()` then render;
  returns `{toc, body}`.

## Commands you will need

| Purpose   | Command (repo root)                          | Expected |
|-----------|----------------------------------------------|----------|
| Install   | `pnpm --filter site add @fumadocs/local-md`  | exit 0   |
| Typecheck | `pnpm --filter site typecheck`               | exit 0   |
| Tests     | `pnpm --filter site test`                    | all pass |
| Tutorial e2e only | `pnpm --filter site exec vitest run --config vitest.e2e.config.ts -t tutorial` (verify the filter syntax against the config first) | tutorial suites pass |

## Suggested executor toolkit

MANDATORY per AGENTS.md: `pnpm dlx @tanstack/intent@latest list`, load
`@tanstack/start-client-core#start-core/server-functions` (createServerFn
patterns) and `#start-core/execution-model`. The local-md APIs above are the
documented contract — verify exact spellings against the installed package's
types, never guess beyond them.

## Scope

**In scope**: `server/tutorial-content.ts`, `lib/tutorial-source.ts`,
`lib/tutorial.ts` (loader glue only), `source.config.ts` (removing the
tutorial collection IF the spike says local-md owns it fully),
`package.json` (the one new dep), the tutorial route loaders.

**Out of scope**: `content/tutorial/**` bytes (content unchanged);
`lib/tutorial-schema.ts` semantics (schema may move, never loosen);
the docs collection and everything under `content/docs`; `registry.json`
consumers outside the tutorial pipeline; repo-root `src/` and `rust/`.

## Steps

### Phase 1: SPIKE (no production code changes)

1. Install the dep in the site only. Read the installed types
   (`node_modules/@fumadocs/local-md/dist/*.d.ts`) and confirm the five
   documented APIs exist as spelled in Current state.
2. Build a scratch module (`apps/site/src/server/tutorial-content-localmd.ts`,
   temporary) wiring `localMd({dir: 'content/tutorial', frontmatterSchema: <repo schema>})`
   + `dynamicLoader`, and a parallel server fn returning one lesson via the
   documented serialize pattern.
3. Fit checks (record each in the report):
   - Custom frontmatter schema round-trips (all 12 lessons parse; compare
     against the current pipeline's parsed output for byte-equal fields).
   - `registry.json` integration: local-md has no registry concept — confirm
     the registry stays a separate eager import consumed by
     `progress-registry.ts` and the pipeline only needs lesson bodies+frontmatter.
   - Cloudflare Workers runtime: local-md is "bundleless (works fully at
     runtime)" — confirm the file reads work in the DEPLOYED worker context
     (prerender/build-time is Node; the worker cannot read arbitrary disk
     paths). If lesson content must ship as worker assets for runtime reads,
     determine local-md's supported mechanism; if none exists, that is a
     NO-GO finding, not something to shim.
   - Render parity: one lesson rendered via `rendererFromSerialized` matches
     the current MDX output (same components, no raw pre, styles intact).
4. GATE: all four fit checks pass = GO. Any fail = NO-GO: delete the scratch
   module, remove the dep, write the findings into plans/README.md
   (DONE-NO-GO), stop.

### Phase 2: MIGRATION (GO only)

5. Replace `server/tutorial-content.ts` internals with the local-md loader,
   preserving the exported server-fn signatures the routes consume (grep the
   consumers first; the route layer must not change in this plan).
6. Wire `watchWithVite(docs)` under `import.meta.env.DEV`.
7. Remove the tutorial collection from `source.config.ts` ONLY if nothing
   else consumes its generated output (grep `.source/` imports for tutorial).
8. Delete dead hand-rolled code; keep `tutorial-schema.ts` as the single
   schema, imported by local-md's `frontmatterSchema`.

**Verify (per step)**: typecheck exit 0; after 8: full `pnpm --filter site test`
green, tutorial e2e journeys pass, `pnpm lint` clean.

## Test plan

Existing tutorial e2e journeys + validators are the gate (solution-checks
validates every lesson statically; the journey drives lessons end to end).
Add one worker-route assertion if the lesson server fn is reachable via a
route the worker sweep covers.

## Done criteria

- [ ] Spike report with the four fit-check results (in plans/README.md notes or the final commit message)
- [ ] GO path: `server/tutorial-content.ts` is a thin local-md wrapper; hand-rolled parsing gone; `pnpm --filter site test` green; lesson rendering pixel-identical per e2e
- [ ] NO-GO path: dep removed, scratch deleted, findings recorded
- [ ] No change to `content/tutorial/**` bytes either way
- [ ] `plans/README.md` updated

## STOP conditions

- The installed local-md types do not match the documented APIs (version gap) — report the actual surface.
- The Cloudflare worker runtime cannot serve lesson reads through any
  documented local-md mechanism (fit check 3) — NO-GO, never hand-roll an
  asset bridge inside this plan.
- Schema migration would require loosening `tutorial-schema.ts` validation.
- Route-layer signatures would have to change to complete Phase 2.

## Maintenance notes

- If GO lands, the same pattern is the candidate for the docs `.md` +
  llms.txt endpoints (ledger item) — separate plan, do not fold in here.
- The registry.json eager imports (ARCH-07 family) remain; revisit with the
  route-loader follow-up noted in plan 004.
