# AGENTS.md (apps/site)

Package-local notes. The root AGENTS.md's rules apply here too; this file
only adds what is specific to the site.

## Reference fixture regeneration

`src/fixtures/reference.json` is generated, not authored. Regenerate it
with:

```
node --experimental-strip-types apps/site/scripts/generate-reference.ts
```

Run from the repo root with `NAPL_BIN` pointing at a built `napl` binary
(or `napl` on `PATH`). The staleness gate (`test/validators/*-staleness*`)
runs the same generator in `--check` mode and fails the build if the
committed fixture no longer matches what the binary would produce; its
failure message prints this exact command.

## Reference MDX regeneration

`content/docs/reference/*.mdx`, `content/docs/reference/meta.json`, and
`src/lib/reference-sources.gen.ts` are all generated from
`src/fixtures/reference.json`, not authored. Regenerate them with:

```
node --experimental-strip-types apps/site/scripts/generate-mdx.ts
```

`reference-sources.gen.ts` carries full source-code excerpts and must stay
server-only: it is imported exclusively by `src/lib/reference-sources.ts`'s
`createServerFn`, never by a client-facing component. The gate is
`test/validators/reference-sources-server-only.test.ts` (requires a
production build first: `pnpm --filter site run build`), which greps every
`dist/client` asset for the excerpt text and fails if any of it leaked.
`test/validators/reference-mdx-staleness.test.ts` runs the generator in
`--check` mode the same way the fixture gate does.

The granular hover popup (`src/components/reference/reference-hover.tsx`)
is built on `fumadocs-twoslash`'s `Popup`/`PopupTrigger`/`PopupContent`
rather than a hand-rolled popover on top of `@base-ui/react` (already a
direct dependency via `fumadocs-ui`). `fumadocs-twoslash` is the
fumadocs-blessed hover-popup implementation, already wired for hover-intent
delay and base-ui's positioning/collision primitives; re-implementing that
state machine directly on `@base-ui/react/popover` would duplicate
fumadocs' own code for no behavioral gain, contrary to platform-first.
