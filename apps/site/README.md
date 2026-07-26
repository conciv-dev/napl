# site

The napl documentation site (TanStack Start + Vite + Cloudflare Workers).

## Scripts

Only the sanctioned script names exist:

- `pnpm dev` — local dev server (`vite dev --port 3002`).
- `pnpm build` — production build (`vite build`).
- `pnpm deploy` — build and deploy the worker (`vite build && wrangler deploy`).
- `pnpm typecheck` — generate fumadocs types then `tsc --noEmit`.
- `pnpm test` — one `vitest run` over four projects (see below).

`pnpm test` is a single vitest invocation whose `vitest.config.ts` declares projects:

- `unit` — `test/*.test.ts`.
- `validators` — `test/validators/**`: the replay-fixture validator, the registry
  append-only check, and the replay-build proof, folded in as vitest tests
  (helpers under `test/helpers/`).
- `e2e` — `test/e2e/**/*.it.test.ts` (boots a dev server via its global setup).
- `worker` — `test/worker/**/*.it.test.ts` (runs the built worker).

The root `test/site-global-setup.ts` runs `fumadocs-mdx` generation and `vite build`
once, so the worker project has a `dist/` to exercise.

## Direct commands for tooling without a script name

These are invoked directly rather than through a package script:

- Cloudflare types: `pnpm exec wrangler types`.
- Preview a build: `pnpm exec vite preview`.
- Run one test project in isolation: `pnpm exec vitest run --config vitest.e2e.config.ts`
  (or `vitest.worker.config.ts` after `pnpm build`, or `vitest.validators.config.ts`).

## Content fixtures

Tutorial lessons and the replay-harness preview no longer ship committed fixtures.
Tutorial lesson data (frontmatter, `files/`, `solution/`, and any replay slot) is read
from real `content/tutorial/**` at request time by a TanStack Start server function and
the route loaders in `src/server/tutorial-content.ts`; the catalog and ordering derive
from `content/tutorial/registry.json` (append-only) plus the fumadocs lesson pages. The
replay-harness preview is computed from a synthetic graph in
`src/lib/replay/preview-graph.ts`. Real tutorial payloads are server-only; only the
visited route's data is delivered to the client. The synthetic replay-harness demo
graph is the deliberate exception, bundled to the client as a self-contained preview
that ships no real tutorial lesson or replay fixture content. The former
`scripts/build-tutorial.ts` and `scripts/build-replay-preview.ts` generators, their
shared replay libraries under `scripts/`, `src/lib/tutorial-index.gen.ts`,
`src/fixtures/tutorial/`, and `src/fixtures/replay/` are deleted. Their build-time
validation guarantees (solution self-checks, prompt-contains justifications,
frontmatter enforcement, replay-trace validation) move to two places: pure vitest tests
over the `content/tutorial/**` fixtures, and the zod enforcement the build and prerender
run themselves (the `loadTutorialIndex` registry checks and the fixture-payload schemas
in `src/server/tutorial-content.ts`). No test imports the server functions. The
`test/helpers/*` replay validators remain authoritative.

### build-fixtures survives until #14 (tombstone)

`scripts/build-fixtures.ts` and its committed outputs (`src/fixtures/modules/*` and
`src/fixtures/showcase-index.json`, consumed through `src/lib/fixtures.ts`) are kept on
the generate-and-commit pipeline on purpose. The showcase loads module data at Worker
runtime through a client query, where there is no filesystem and no wasm (wasm is
stripped from the server bundle by `dropWasmFromServerBundle` in `vite.config.ts`).
`build-fixtures.ts` reads arbitrary map-driven file paths and parses `.mapl` through
wasm, so a faithful server-side replacement cannot run at Worker runtime with the
current toolchain. It needs #14 to provide a runtime-capable parser and runtime file
access. Regenerate the retained fixtures with:

```bash
node --experimental-strip-types scripts/build-fixtures.ts
```

Recommended replacement for #14: prerender per-module JSON as static assets at build,
where filesystem and wasm are available, reusing the `build-fixtures.ts` derivation
verbatim, and have the client fetch them by URL. Confirm first that TanStack Start
prerenders enumerated `pages` server-route endpoints into static assets in this
version, since the existing `llms.txt` and `docs/{$}.md` server routes are not
auto-prerendered. `build-fixtures.ts` is standalone and imports none of the
`test/helpers/*` validators.
