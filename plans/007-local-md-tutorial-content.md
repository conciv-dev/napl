# Plan 007: Spike @fumadocs/local-md as the tutorial content pipeline

> **Executor instructions**: This is a SPIKE with a go/no-go gate, then a
> conditional migration. Follow steps in order; the migration steps run ONLY
> if the gate passes. STOP conditions apply throughout. Update the status row
> in `plans/README.md` when done (DONE-GO, DONE-NO-GO with findings, or
> BLOCKED).
>
> **Drift check (run first)**: `git diff --stat fa042ce..HEAD -- apps/site/src/server apps/site/src/lib/tutorial-source.ts apps/site/src/lib/tutorial.ts apps/site/source.config.ts packages/ui-kit-tutorial`
> This plan runs AFTER plan 005 stage E (hard ordering — see Status), so the
> tutorial pipeline lives in `packages/ui-kit-tutorial` except
> `lib/tutorial-source.ts` and `source.config.ts`, which stay in the app.
> Confirm that layout before starting; if 005E has NOT landed, STOP — do not
> run this plan against the pre-split tree.

## Handoff (no git)

Repository policy (AGENTS.md): executors NEVER stage or commit — the
orchestrator verifies and commits with explicit-path staging. Do not run any
git mutation; leave all changes in the working tree and list every
changed/created/deleted path in your final report.

## Status

- **Priority**: P2
- **Effort**: M (spike S, migration M)
- **Risk**: MED
- **Depends on**: 005 stage E (HARD — one supported order, decided). The
  loader/server-fn code this plan rewrites lives in
  `packages/ui-kit-tutorial`; the new dependency is added THERE, not to the
  site. Content (`content/tutorial/**`) and `source.config.ts` remain
  app-side either way.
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
- Tutorial content layout (verified): one DIRECTORY per lesson —
  `apps/site/content/tutorial/<number>-<slug>/lesson.mdx` (e.g.
  `01-what-is-a-prompt/lesson.mdx`), plus `registry.json` at the collection
  root. Not flat `NN-*.mdx` files; nested assets live beside each `lesson.mdx`.
- Docs collection (`content/docs`) stays on fumadocs-mdx — OUT of scope here.

Documented @fumadocs/local-md surface — PROVISIONAL until Step 1 verifies it
against the installed package's .d.ts; no claim below becomes an
implementation instruction before that verification (from
fumadocs.dev/docs/integrations/content/local-md, read 2026-07-26):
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
| Install   | `pnpm --filter @napl-lang/ui-kit-tutorial add @fumadocs/local-md` | exit 0 |
| Typecheck | `pnpm --filter @napl-lang/ui-kit-tutorial typecheck && pnpm --filter site typecheck` | exit 0 |
| Tests     | `pnpm --filter site test`                    | all pass |
| Tutorial e2e only | `pnpm --filter site exec vitest run --config vitest.e2e.config.ts -t tutorial` (verify the filter syntax against the config first) | tutorial suites pass |
| Worker-runtime check | `pnpm --filter site build`, then from `apps/site`: `pnpm exec wrangler dev --local` and request a tutorial lesson URL (fit check 3 below) | lesson body served under workerd |

## Suggested executor toolkit

MANDATORY per AGENTS.md: `pnpm dlx @tanstack/intent@latest list`, load
`@tanstack/start-client-core#start-core/server-functions` (createServerFn
patterns) and `#start-core/execution-model`. The local-md APIs above are the
documented contract — verify exact spellings against the installed package's
types, never guess beyond them.

## Scope

**In scope** (post-005E paths): the tutorial content pipeline inside
`packages/ui-kit-tutorial/src/` (the moved `tutorial-content` server-fn
module and loader glue), `apps/site/src/lib/tutorial-source.ts` (stays
app-side; collection accessor), `apps/site/source.config.ts` (removing the
tutorial collection IF the spike says local-md owns it fully),
`packages/ui-kit-tutorial/package.json` (the one new dep),
`apps/site/vite.config.ts` (Phase 2 dev-watcher plugin ONLY), the tutorial
route loaders.

**Out of scope**: `content/tutorial/**` bytes (content unchanged);
`lib/tutorial-schema.ts` semantics (schema may move, never loosen);
the docs collection and everything under `content/docs`; `registry.json`
consumers outside the tutorial pipeline; repo-root `src/` and `rust/`.

## Steps

### Phase 1: SPIKE (no production code changes)

1. Install the dep in `@napl-lang/ui-kit-tutorial` only. Read the installed
   types at `packages/ui-kit-tutorial/node_modules/@fumadocs/local-md/dist/*.d.ts`
   (pnpm links direct deps under the DEPENDENT package's node_modules, not
   the repo root) and confirm the five documented APIs exist as spelled in
   Current state. Any mismatch → the APIs section is provisional; the
   installed .d.ts wins.
2. Build a scratch module (`packages/ui-kit-tutorial/src/tutorial-content-localmd.ts`,
   temporary) wiring `localMd({dir: <absolute path to apps/site/content/tutorial>, frontmatterSchema: <repo schema>})`
   + `dynamicLoader`, and a parallel server fn returning one lesson via the
   documented serialize pattern.
3. Fit checks (record each in the report):
   - Custom frontmatter schema round-trips (all 12 lessons parse; compare
     against the current pipeline's parsed output for byte-equal fields).
   - `registry.json` integration: local-md has no registry concept — confirm
     the registry stays a separate eager import consumed by
     `progress-registry.ts` and the pipeline only needs lesson bodies+frontmatter.
   - Cloudflare Workers runtime, OPERATIONALIZED (prerender/build-time is
     Node; the deployed worker cannot read arbitrary disk paths): build the
     site (`pnpm --filter site build`), then from `apps/site` run
     `pnpm exec wrangler dev --local` (workerd, the same runtime as deploy)
     and request one tutorial lesson URL that exercises the local-md server
     fn. ACCEPTANCE: the response contains the lesson body text (compare a
     known sentence from that lesson's `lesson.mdx`). A workerd error about
     file access (`no such module 'node:fs'`, ENOENT, or similar) = fit
     check FAILED. If lesson content would have to ship as worker assets for
     runtime reads, that mechanism must be documented by local-md itself; if
     none exists, that is a NO-GO finding, not something to shim.
   - Render parity: one lesson rendered via `rendererFromSerialized` matches
     the current MDX output (same components, no raw pre, styles intact).
4. GATE: all four fit checks pass = GO. Any fail = NO-GO: delete the scratch
   module, remove the dep, write the findings into plans/README.md
   (DONE-NO-GO), stop.

### Phase 2: MIGRATION (GO only)

5. Replace `server/tutorial-content.ts` internals with the local-md loader,
   preserving the exported server-fn signatures the routes consume (grep the
   consumers first; the route layer must not change in this plan).
6. Dev hot reload: read the installed `@fumadocs/local-md/dev/vite` .d.ts
   first — it is authoritative over the doc names quoted in Current state.
   The configuration point is `apps/site/vite.config.ts`: add the exported
   Vite plugin (documented name `localContentPlugin()`) to the site's
   `plugins` array, dev-gated the way the installed API prescribes; if the
   installed surface is instead the `watchWithVite(docs)` form, wire it
   where its types say (plugin array vs server hook) — never guess between
   the two, read the types.
7. Remove the tutorial collection from `source.config.ts` ONLY if nothing
   else consumes its generated output (grep `.source/` imports for tutorial).
8. Delete dead hand-rolled code; keep `tutorial-schema.ts` as the single
   schema, imported by local-md's `frontmatterSchema`.

**Verify (per step)**: typecheck exit 0; after 8: full `pnpm --filter site test`
green, tutorial e2e journeys pass, `pnpm lint` clean.

## Test plan

Existing tutorial e2e journeys + validators are the gate (solution-checks
validates every lesson statically; the journey drives lessons end to end).
There is NO existing automated worker-runtime suite (verified: no
`apps/site/test/worker/` dir) — the wrangler-dev check in fit check 3 is the
worker-runtime evidence for this plan, run manually and recorded verbatim
(command + response excerpt) in the report on BOTH the spike and, if GO, the
final migrated state.

Mandatory final verification (AGENTS.md): `pnpm exec fallow audit
--changed-since main --format json` → nothing flagged INTRODUCED. Render
parity (fit check 4 and the GO done criterion) is proven with screenshots of
one tutorial lesson at 1440x900 AND 1280x720 in BOTH themes, before vs
after, each actually inspected — not by curl or DOM dumps.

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
