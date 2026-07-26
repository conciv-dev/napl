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

## Generated content fixtures (legacy)

The `scripts/build-fixtures.ts`, `scripts/build-tutorial.ts`, and
`scripts/build-replay-preview.ts` generators still write the committed
`src/fixtures/**` JSON and `src/lib/tutorial-index.gen.ts`. Regenerate with:

```bash
node --experimental-strip-types scripts/build-fixtures.ts
node --experimental-strip-types scripts/build-tutorial.ts
node --experimental-strip-types scripts/build-replay-preview.ts
```

This generate-and-commit pipeline is slated for replacement by vite/fumadocs-native
loading; the `scripts/` folder is removed by that follow-up slice. Its validation
guarantees (solution self-checks, prompt-contains justifications, frontmatter
enforcement, replay-trace validation) are already covered by
`test/build-tutorial-justifications.test.ts`, `test/tutorial-frontmatter.test.ts`,
and `test/validators/verify-replay-build.test.ts`.

The validation helpers exist in two copies. The `test/helpers/*` copies are
authoritative for validation and are the only ones that may change. The `scripts/*`
copies are frozen at their current content and must never be edited: they are deleted
wholesale by the upcoming content-pipeline slice. No synchronization between the two
sets is performed or expected in the interim.
