# Plan 005: Split apps/site into private workspace packages (aidx pattern)

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat fa042ce..HEAD -- apps/site/src packages pnpm-workspace.yaml`
> Plans 001-004 land before this one and WILL show as drift in apps/site/src —
> that is expected. Re-read the current import paths for every module you move
> (the boundary table below records the pre-001 paths); on any OTHER structural
> surprise, STOP.

## Status

- **Priority**: P1 (maintainer-ordered)
- **Effort**: L (executed as five independently-landable stages)
- **Risk**: MED
- **Depends on**: 001, 002, 004 — ALL hard requirements (Stage C's mount and
  loader-injection boundaries assume the post-002 ClientOnly mounts and the
  post-004 fixture data seam). 003 recommended first so packages are born
  without the shiki defect.
- **Category**: tech-debt
- **Planned at**: commit `fa042ce`, 2026-07-26

## Why this matters

The maintainer has decided the site becomes a thin composition shell over
small private workspace packages, mirroring the reference monorepo at
`~/Public/web/aidx` (the design reference of record per AGENTS.md). The split
is boundary hygiene: it makes feature surfaces independently testable and
typecheckable, isolates their dependencies (e.g. `@tanstack/react-pacer` is
used by exactly one feature), and gives the coming store-era data layer a
single place to plug in per feature. Know what it is NOT: the split itself
moves almost no client bytes — every feature is already route-code-split;
the byte wins live in plans 002/003/004.

## Current state

The site is ~7.7k LOC across ~110 files. Heavy logic (editor, replay engine,
checker, fixture format types) already lives in `packages/napl-editor`. What
splits out is view code plus glue libs. Import graph facts (verified):

- Layering: `routes/` → `components/{feature}` → `components/ui` + `lib/` →
  `@napl-lang/*`. Alias `@/* → src/*` (site tsconfig).
- After plan 001: `StaticEditor`, `ObjectiveBar`, and `prompt-file` live in
  `@napl-lang/editor`; `lib/` and `server/` no longer import from
  `components/`.
- `components/ui/*` (9 primitives: button, accordion, popover, slider, sheet,
  toggle, toggle-group, preview-card, input) are built on `@base-ui/react`
  (NOT radix) and import only `@/lib/utils` (`cn`) and each other.
- `components/theme/*` couples to the server: `site-theme-toggle.tsx:4`
  imports `updatePrefs` from `@/server/session`; `theme-context.tsx:2`
  imports a type from there.
- Replay is scattered: `components/replay/{replay-playground.tsx,replay-playground-store.ts}`,
  `lib/replay-restore.ts`, `lib/replay-preview.ts`, `lib/replay-selection.ts`,
  `lib/replay/preview-graph.ts`. Replay and tutorial share `PlayedEntry` from
  `lib/state-codecs/draft-codec`.
- Tutorial-runtime is the most tangled: 5 components + `lib/lesson-draft/*` +
  `lib/tutorial*.ts` + `lib/state-codecs/*` + `server/tutorial-content.ts` +
  `routes/tutorial/*`; `source.config.ts` imports `lib/tutorial-schema`;
  tutorial consumes replay (`tutorial-playground.tsx:8` imports
  `ReplayPlayground`).
- Fixtures stay app-side as data (plan 004); only their TYPE contract
  (`ShowcaseModule` etc. in `lib/fixtures.ts:4-77`) is shared.
- `components/mdx.tsx` (44 LOC) is the composition root — it stays in the app.

### The aidx pattern to copy (read these files for the live exemplars)

- `~/Public/web/aidx/packages/` — flat, purpose-named package family
  (`ui-kit-system`, `ui-kit-chat`, ...); apps stay thin shells.
- INTERNAL (private) packages export TypeScript SOURCE directly, no build:
  `~/Public/web/aidx/packages/vitest-config/package.json` —
  `"private": true`, `"type": "module"`, `"exports": {".": "./src/reporters.ts"}`,
  scripts only `typecheck` / `lint` / `test`.
- Published packages (NOT our case here) add dist builds + `files` +
  `publishConfig` — see `~/Public/web/aidx/packages/ui-kit-system/package.json`.
  Do not copy the publish machinery for these private site packages.
- napl repo constraint (memory/allowlist, enforced): package scripts may ONLY
  be `build`, `typecheck`, `test`, `lint`, `dev`, `deploy`. Source-exporting
  private packages need only `typecheck`, `lint`, `test` (with
  `vitest run --passWithNoTests` where a package starts with no tests).

### Target packages (extraction order = risk order)

Naming ruling (maintainer, 2026-07-26): the ui-kit-* family under the
existing scope, matching aidx exactly (ui-kit-system, ui-kit-chat, ...).
Primitives take the aidx name for that role: ui-kit-system.

| Stage | Package dir | Name | Contents (post-001 paths) | Known seams to cut |
|---|---|---|---|---|
| A | `packages/ui-kit-system` | `@napl-lang/ui-kit-system` | `components/ui/*` + `cn` (from `lib/utils.ts`) | none — CLEAN-CUT |
| B | `packages/ui-kit-rendered-doc` | `@napl-lang/ui-kit-rendered-doc` | `components/rendered-doc/*`, `lib/rendered-doc/{ast-types,joins,layer-inputs,slug-index}.ts` | imports ui-kit-system primitives; `lib/state-codecs/layers-codec` imports `layer-inputs` (invert: layers-codec consumes the package export); rendered-doc fixture LOADER stays in app (plan 004) |
| C | `packages/ui-kit-playground` | `@napl-lang/ui-kit-playground` | `components/playground/*` (post-002 mounts), `components/napl-example/*`, `lib/{use-napl-wasm,napl-wasm.browser,attribution,use-stable,lazy-mount,container-orientation-store}.ts` | fixture TYPES move to this package's `src/types.ts` (AUTHORITATIVE — no alternative); the fixture data LOADER stays in app and is passed in via props/loader injection (see Stage C notes) |
| D0 | `packages/ui-kit-state-codecs` | `@napl-lang/ui-kit-state-codecs` | `lib/state-codecs/*` (whole dir) | DECIDED upfront: replay AND tutorial both consume the `PlayedEntry`/codec contract, so it is its own package, extracted FIRST in stage D; `layers-codec.ts` imports `layer-inputs` from `@napl-lang/ui-kit-rendered-doc` (post-B direction) |
| D | `packages/ui-kit-replay` | `@napl-lang/ui-kit-replay` | `components/replay/*`, `lib/replay-restore.ts`, `lib/replay-preview.ts`, `lib/replay-selection.ts`, `lib/replay/preview-graph.ts` | depends on ui-kit-state-codecs (D0) for `PlayedEntry` |
| E | `packages/ui-kit-tutorial` | `@napl-lang/ui-kit-tutorial` | `components/tutorial/*`, `lib/lesson-draft/*`, `lib/tutorial.ts`, `lib/tutorial-schema.ts`, `server/tutorial-content.ts` — but NOT `lib/tutorial-source.ts` (it imports the `collections/server` virtual module, which is generated by the app's fumadocs-mdx plugin and is APP-BOUND; it stays in `apps/site/src/lib/`) | depends on ui-kit-replay + ui-kit-state-codecs; `source.config.ts` must import ONLY the schema entry (`@napl-lang/ui-kit-tutorial/schema` subpath export); server fn stays importable by the app's route |

The theme components + `server/session.ts` STAY in the app (they are the
app's session/prefs surface; the seam was judged not worth a package).
`mermaid.tsx`/`mermaid-content.tsx` stay in the app (58 LOC, not worth it).

## Suggested executor toolkit

MANDATORY per AGENTS.md: run `pnpm dlx @tanstack/intent@latest list` from the
repo root; if a listed skill matches the package you are extracting, load it
before moving files. For every stage load
`@tanstack/start-client-core#start-core/execution-model` (isomorphic-by-default
rules — moved modules keep their environment semantics). Route code-splitting
context you must respect WITHOUT touching config: the `tanstackStart()` Vite
plugin manages the router plugin and automatic route code splitting
INTERNALLY; `@tanstack/router-plugin` is a transitive dependency and must
stay that way — never add it to any package.json, never add it as a Vite
plugin entry, never configure it directly. The extraction constraint is
behavioral only: route modules keep importing feature packages the same way
(static imports inside route files stay route-split by Start; do not convert
route-lazy imports into eager imports from the app shell).
Assemble-from-packages is the standing UI rule: never hand-roll a primitive
during a move; if a moved component needs something new, it comes from the
already-adopted libraries (fumadocs-ui, @base-ui/react, react-resizable-panels,
lucide, motion, zustand, TanStack).

## Commands you will need

| Purpose   | Command (repo root)                          | Expected |
|-----------|----------------------------------------------|----------|
| Install   | `pnpm install`                               | exit 0   |
| Typecheck one pkg | `pnpm --filter @napl-lang/ui-kit-system typecheck` | exit 0 |
| Site typecheck | `pnpm --filter site typecheck`          | exit 0   |
| Site tests | `pnpm --filter site test`                   | all pass |
| Lint      | `pnpm lint`                                  | exit 0   |
| Workspace sanity | `pnpm ls --depth -1 --filter '@napl-lang/*'` | lists the new packages |

`pnpm-workspace.yaml` already includes `packages/*` — new dirs are picked up
by `pnpm install` with no config change (verify by reading the file first).

## Scope

**In scope**: the moves in the table; new `package.json` + `tsconfig.json` per
package; site `package.json` gaining the workspace deps; import-path updates
in `apps/site/src`; per-package vitest config only when a package takes its
tests with it.

**Out of scope**:
- ANY behavior change. Every stage is `git mv` + import rewrites + manifests.
- `content/`, `routes/` structure, `router.tsx`, `start.ts` (app shell stays).
- Fixture data (plan 004 owns it) and `scripts/build-fixtures.ts`.
- `src/` and `rust/` at the repo root (language toolchain — concurrent
  campaign; NEVER stage or commit paths there).
- The Base UI vs radix/shadcn convention question — flagged to the
  maintainer separately; Stage A moves the primitives AS THEY ARE.

## Handoff (no git)

Repository policy (AGENTS.md): executors NEVER stage or commit — the
orchestrator verifies and commits with explicit-path staging. Do not run
`git add`, `git commit`, `git stash`, `git checkout`, `git reset`, or
`git clean`. Stage discipline replaces branch-per-stage: after each stage's
battery is green, STOP and report the stage's full changed-path list to the
orchestrator, then WAIT for the go-ahead before starting the next stage (the
orchestrator commits each stage so every stage remains independently
landable).

## Steps (repeat this recipe per stage, A through E, in order)

### Step 1: Manifest first

Create `packages/<dir>/package.json` on the aidx internal pattern:

```json
{
  "name": "@napl-lang/ui-kit-<feature>",
  "version": "0.0.0",
  "private": true,
  "type": "module",
  "exports": {
    ".": "./src/index.ts"
  },
  "scripts": {
    "typecheck": "tsc -p tsconfig.json --noEmit",
    "lint": "oxlint",
    "test": "vitest run --passWithNoTests"
  }
}
```

Add subpath exports where the table says so (e.g. ui-kit-tutorial `"./schema"`).
Copy the tsconfig shape from `packages/napl-editor/tsconfig.json` and adjust
includes.

`sideEffects` (deliberately absent from the template — set it per package):
`"sideEffects": false` is safe ONLY for packages
whose modules contain zero side-effect imports. Audit each package's moved
files for CSS imports before setting it —
`components/tutorial/tutorial-playground*.tsx` imports
`'@napl-lang/editor/styles.css'` (verified), so ui-kit-tutorial must list
the importing file(s) in a `sideEffects` array instead of `false`. Same
audit per package; when in doubt list the file, never mislabel.

Dependency baseline per package (derived from the actual import statements
on 2026-07-26; re-derive from the moved files at execution time — if your
derived set differs from this table, report the diff before installing).
`react` and `react-dom` are peerDependencies everywhere (match
`packages/napl-editor/package.json`); everything else is a regular
dependency; workspace packages use `workspace:*`:

| Package | dependencies |
|---|---|
| ui-kit-system | `@base-ui/react`, `class-variance-authority`, `clsx`, `tailwind-merge`, `lucide-react` |
| ui-kit-rendered-doc | `lucide-react`, `@napl-lang/editor` (StaticEditor post-001), `@napl-lang/ui-kit-system` |
| ui-kit-playground | `@base-ui/react`, `@napl-lang/editor`, `@napl-lang/wasm`, `@tanstack/react-query`, `@tanstack/react-router`, `fumadocs-ui`, `motion`, `react-resizable-panels`, `zustand`, `@napl-lang/ui-kit-system` |
| ui-kit-state-codecs | `lz-string`, `zod`, `@napl-lang/ui-kit-rendered-doc` (layers-codec imports `layer-inputs`) |
| ui-kit-replay | `@napl-lang/editor`, `lucide-react`, `zustand`, `@napl-lang/ui-kit-system`, `@napl-lang/ui-kit-state-codecs` |
| ui-kit-tutorial | `@napl-lang/editor`, `@tanstack/react-router`, `fumadocs-core`, `lucide-react`, `yaml`, `zod`, `zustand`, `@napl-lang/ui-kit-system`, `@napl-lang/ui-kit-replay`, `@napl-lang/ui-kit-state-codecs` |

`@tanstack/react-pacer` does NOT move: its only import site is
`routes/tutorial/$lessonId.tsx` (verified), a route file that stays in the
app. It remains a site dependency.

**Verify**: `pnpm install` → exit 0; `pnpm ls --depth -1 --filter @napl-lang/ui-kit-<feature>` lists it.

### Step 2: Move the sources (plain `mv` — you do not run git)

Move the table's files into `packages/<dir>/src/`, create `src/index.ts`
exporting the public surface (ONLY what the app or other packages import —
run `grep -rn "from '@/components/<feature>" apps/site/src` first and export
exactly that list, nothing more).

Import/export hygiene (hard rules, matching `packages/napl-editor` and the
aidx exemplars):
- Consumers import ONLY the package name and its DECLARED subpaths
  (`@napl-lang/ui-kit-<feature>`, `@napl-lang/ui-kit-tutorial/schema`).
  NEVER a deep path into another package (`@napl-lang/<pkg>/src/...`) and
  never a relative path that crosses a package boundary.
- The `exports` map lists each entry explicitly — no `"./*"` wildcard
  subpaths, no glob patterns.
- `src/index.ts` uses explicit named exports; no `export *` barrels.
- WITHIN a package, files import each other by relative path as usual.
- `turbo.json` needs NO change for the new packages.

**Verify**: `pnpm --filter @napl-lang/ui-kit-<feature> typecheck` → exit 0.

### Step 2b: Hook-approval allowlist paths

The repo gates `useState`/`useEffect`/`useRef` behind a PER-FILE PATH
allowlist in `tools/oxlint/napl-rules.js` (around line 21). If a moved file
is on that list (currently `apps/site/src/components/tutorial/tutorial-nav-sheet.tsx`
and `apps/site/src/routes/tutorial/$lessonId.tsx` are the site-side entries),
update its path in the allowlist in the SAME commit as the move — the entry
is approval-scoped to the file, so a path update is not a new approval. Never
add NEW files to the allowlist in this plan; a move that suddenly needs a new
hook is a STOP condition.

**Verify**: `pnpm lint` → exit 0 (the approved-react-hooks rule passes).

### Step 3: Rewire the app

Replace every `@/components/<feature>/...` (and moved `@/lib/...`) import in
`apps/site/src` with the package import. Add the workspace dep to
`apps/site/package.json` (`"@napl-lang/ui-kit-<feature>": "workspace:*"`).

**Verify**: `grep -rn "@/components/<feature>" apps/site/src` → no matches;
`pnpm --filter site typecheck` → exit 0.

### Step 4: Stage battery

`pnpm --filter site test && pnpm lint`.

**Verify**: all green. Report the stage's changed paths to the orchestrator
and WAIT for the go-ahead before starting the next stage (see Handoff).

### Stage-specific notes

- **Stage A**: `cn` moves to `packages/ui-kit-system/src/cn.ts` and is exported;
  the app's `lib/utils.ts` either re-exports it (keeping `@/lib/utils` alive
  for non-moved code) or every `cn` import in the app switches to the package.
  Pick the re-export: smaller diff, and later stages consume the package
  directly.
- **Stage B**: after moving, `lib/state-codecs/layers-codec.ts:1` imports
  `layer-inputs` FROM the package (`@napl-lang/ui-kit-rendered-doc`); that is
  the correct direction (codec consumes the feature's input contract).
- **Stage C**: `NaplPlayground`'s data comes via `useSuspenseQuery(queryFn: () => loadShowcaseModule(module))`.
  The loader stays in the app. Cut: the package components accept the
  ALREADY-LOADED `ShowcaseModule` (they mostly do: `PlaygroundData` resolves
  the query and passes `data` down). Move the query wrapper itself
  (`NaplPlayground`, `PlaygroundData`) into the package but inject the loader:
  export a `NaplPlayground` that takes `loadModule: (name: string) => Promise<ShowcaseModule>`
  as a prop with the app's `mdx.tsx`/routes supplying `loadShowcaseModule`.
  The `ShowcaseModule` TYPE and its sub-interfaces move from `lib/fixtures.ts`
  into the package's `src/types.ts` (the app's `lib/fixtures.ts` imports the
  type back from the package). This is the ONLY destination for the fixture
  types — the table cell is authoritative. If this inversion balloons (more
  than ~10 call sites need the prop), STOP and report the actual count.
- **Stage D0** (decided upfront, runs before D): extract `lib/state-codecs/*`
  to `packages/ui-kit-state-codecs` (`@napl-lang/ui-kit-state-codecs`, same
  manifest recipe, deps per the table). Replay and tutorial BOTH depend on
  it; do not fold the codecs into either feature package.
- **Stage D**: consolidate the scattered replay files into `src/` flat;
  depend on `@napl-lang/ui-kit-state-codecs` for `PlayedEntry` and codec
  imports.
- **Stage E**: `source.config.ts` runs at build time in the site — its import
  must be the `./schema` subpath which pulls ONLY `tutorial-schema.ts` (no
  React, no components) to keep the MDX build light. `server/tutorial-content.ts`
  moves into the package as a plain module; the app keeps a thin
  `src/server/tutorial-content.ts` re-export if the route imports it by that
  path, or the route imports the package directly — prefer the direct import.
  `lib/tutorial-source.ts` STAYS in the app: it imports the app-bound
  `collections/server` virtual module (fumadocs-mdx generates it into the
  app's `.source/`; a workspace package cannot resolve it). Rewire its
  imports of moved tutorial modules to the package.

## Test plan

- Per stage: full existing site suite (e2e is the behavior gate; the split is
  supposed to be invisible).
- Tests that move with their code: check `apps/site/test/` for suites that
  import moved modules directly (e.g. `p-codec.test.ts`,
  `lesson-draft-controller.test.ts` for Stage D/E) — move them into the
  owning package's `test/` dir and give that package a real vitest config
  (copy the site's `vitest.unit.config.ts` shape). The site's aggregate
  `pnpm test` keeps covering the app-level journeys.

## Done criteria (per stage; final after E)

- [ ] `pnpm --filter site typecheck && pnpm --filter site test && pnpm lint` all exit 0
- [ ] `pnpm --filter '@napl-lang/ui-kit-*' typecheck` exits 0 for every new package
- [ ] `apps/site/src/components/` contains only: `landing`, `mdx.tsx`,
      `mermaid*.tsx`, `not-found.tsx`, `showcase` (unless judged into C),
      `theme` — the split features are gone
- [ ] `@tanstack/react-pacer` REMAINS in `apps/site/package.json` (its only consumer, `routes/tutorial/$lessonId.tsx`, stays in the app) and no moved package imports it
- [ ] `pnpm --filter site build` output equivalent: `du -sh apps/site/dist/client` within ±5% of pre-split (this plan must NOT grow the bundle)
- [ ] `pnpm exec fallow audit --changed-since main --format json` → nothing flagged INTRODUCED (run per stage AND after E)
- [ ] After stage E: screenshots at 1440x900 AND 1280x720 in BOTH themes for: landing hero, a docs page, a rendered-doc page, one tutorial lesson, the replay surface — each actually inspected and listed in the report (curl/status codes are not UI evidence)
- [ ] No paths under `src/` or `rust/` (repo root) touched
- [ ] `plans/README.md` status row updated per stage

## STOP conditions

- Plan 001 has not landed (`grep -rn "playground/static-editor" apps/site/src`
  returns matches) — this plan's boundaries assume the seams.
- A stage's import rewiring surfaces a cycle between two new packages
  (pnpm will fail install, or typecheck loops) — report the cycle edge; do
  not merge the two packages silently.
- Stage C's loader inversion exceeds ~10 call sites (see note) — report.
- Vite/Rolldown chunking changes materially after a stage (client dist ±>5%):
  investigate before proceeding; the toolchain is bleeding-edge (Vite 8 +
  TS 7) and chunk regressions are a named risk.
- Heavy uncommitted churn under repo-root `src/` or `rust/` — concurrent
  toolchain campaign; never stage, commit, or revert those paths.

## Maintenance notes

- New feature code goes INTO a ui-kit-* package, not `apps/site/src/components` —
  the app is a shell (routes, theme/session, mdx composition, mermaid).
- The showcase components were left app-side unless Stage C naturally absorbs
  them (they consume playground + rendered-doc); revisit after C/D land.
- Direction follow-ups that build on this split: store-backed fixtures
  (`eventGraph`) and the `{head, objects}` store-export browser transport —
  each becomes a data-layer swap inside ONE package instead of a site-wide
  hunt. See `plans/README.md` direction notes.
- Maintainer question left open deliberately: Base UI vs the documented
  radix/shadcn convention (`components.json` + `shadcn` dep are dead if Base
  UI is blessed) — resolve in AGENTS.md, not in code, before Stage A if
  possible; Stage A does not block on it.
