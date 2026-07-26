# Plan 003: Shiki language allowlist + tree-shake safety for @napl-lang/editor

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat fa042ce..HEAD -- apps/site/src/components/napl-example packages/napl-editor/package.json apps/site/src/components/playground/napl-playground.tsx`
> On any in-scope drift, compare "Current state" excerpts before proceeding;
> mismatch = STOP.

## Status

- **Priority**: P1
- **Effort**: S-M
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `fa042ce`, 2026-07-26

## Why this matters

The client dist ships shiki's ENTIRE bundled language catalog (~47 grammar
chunks including `emacs-lisp` 764K, `cpp` 612K, `wolfram` 260K) because
`DynamicCodeBlock` from fumadocs-ui registers the full `bundledLanguages` map.
The site's own code enumerates exactly which languages it can ever ask for: a
closed 9-entry extension map plus a `yaml` default. Cutting the catalog to
that allowlist removes several MB from `dist/client` and stops any doc page
from lazily fetching a 600K grammar. Separately, `@napl-lang/editor` lacks
`"sideEffects": false` while the landing route imports its barrel for plain
string constants — one tree-shake regression away from CodeMirror in the hero
chunk.

## Current state

- `apps/site/src/components/napl-example/napl-example-fallback.tsx:1-27`:

  ```tsx
  import {DynamicCodeBlock} from 'fumadocs-ui/components/dynamic-codeblock'
  ...
  const LANG_BY_EXTENSION: Record<string, string> = {
    ts: 'typescript', tsx: 'typescript', js: 'javascript', jsx: 'javascript',
    mjs: 'javascript', cjs: 'javascript', json: 'json', toml: 'toml', rs: 'rust',
  }
  const shikiLangForFilename = (name: string): string => { ... ?? 'yaml' }
  ```

  So the complete language need is: typescript, javascript, json, toml, rust,
  yaml — plus whatever `source.config.ts` pins for MDX code fences.

- `apps/site/source.config.ts:36` — MDX (build-time) highlighting is already
  restricted to `napl/mapl/napl-help/yaml/markdown` custom grammars; the
  runtime `DynamicCodeBlock` path ignores that and registers everything.
- Built evidence: `apps/site/dist/client/assets/dist-C9bVMkki.js` contains a
  `__vite__mapDeps` table enumerating every shiki grammar; heavy chunks
  `emacs-lisp-*.js` (764K), `cpp-*.js` (612K) exist in `dist/client/assets`.
- `packages/napl-editor/package.json` — has NO `sideEffects` field (verified).
- `apps/site/src/components/playground/napl-playground.tsx:3` —
  `import {CHROME, DOT, ...} from '@napl-lang/editor'` (barrel import of pure
  string constants; the same barrel's line 1 re-exports the CodeMirror editor).
- fumadocs-ui manifest range `^16.10.2` (`apps/site/package.json:35`);
  INSTALLED version 16.12.0. Verified against the installed .d.ts
  (`apps/site/node_modules/fumadocs-ui/dist/components/dynamic-codeblock*.d.ts`):
  - The PUBLIC `fumadocs-ui/components/dynamic-codeblock` export OMITS the
    `highlighter` prop (`Omit<..., 'highlighter' | 'options'>` with `options`
    re-added optional). You cannot inject a custom highlighter through it.
  - The CORE export `fumadocs-ui/components/dynamic-codeblock.core` exposes
    `highlighter: HighlighterCore | (() => HighlighterCore | PromiseLike<HighlighterCore>)`
    plus a REQUIRED `options: DistributiveOmit<UseShikiOptions, 'lang'>`.
    This is the injection point this plan uses.

## Commands you will need

| Purpose   | Command (repo root)                          | Expected |
|-----------|----------------------------------------------|----------|
| Typecheck | `pnpm --filter site typecheck`               | exit 0   |
| Build     | `pnpm --filter site build`                   | exit 0   |
| Tests     | `pnpm --filter site test`                    | all pass |
| Grammar check | `ls apps/site/dist/client/assets \| grep -E 'emacs-lisp\|cpp-\|wolfram'` | NO output after this plan |

## Suggested executor toolkit

MANDATORY per AGENTS.md: run `pnpm dlx @tanstack/intent@latest list` from the
repo root and load matching skills before editing. For this plan load
`@tanstack/start-client-core#start-core/execution-model` (client/server
boundaries). Do NOT invent fumadocs APIs; the documented mechanism (verified
against fumadocs docs, sources
`apps/docs/content/docs/headless/utils/shiki.mdx` and
`docs/ui/components/dynamic-codeblock.mdx` in the fumadocs repo) is:

- `createShikiFactory` from `fumadocs-core/highlight/shiki`:
  `createShikiFactory({async init(options) { const {createHighlighter, createJavaScriptRegexEngine} = await import('shiki'); return createHighlighter({langs: [...], themes: [...], langAlias: options?.langAlias, engine: createJavaScriptRegexEngine()}) }})`
  is the fine-grained-bundle path.
- The shiki options surface includes `fallbackLanguage` (used when a language
  is not in the bundle), `lazy` (default true), and `onError`.
- The highlighter is injected via the CORE component
  (`fumadocs-ui/components/dynamic-codeblock.core`), NOT the public one — see
  Current state for the verified 16.12.0 prop shapes. Pass the factory
  function form to `highlighter` and keep passing the shiki options through
  the required `options` prop.

Confirm the factory accessor's exact name against the installed
`fumadocs-core/highlight/shiki` .d.ts before writing code; the docs above
define the mechanism, the installed .d.ts defines the spelling.

## Scope

**In scope**:
- `apps/site/src/components/napl-example/napl-example-fallback.tsx`
- A new site-local wrapper for `DynamicCodeBlock` if the allowlist requires
  one (e.g. `apps/site/src/components/ui/code-block.tsx`)
- Any other `DynamicCodeBlock`/`CodeBlock` runtime usage found by
  `grep -rn "DynamicCodeBlock\|dynamic-codeblock" apps/site/src`
- `packages/napl-editor/package.json` (add `"sideEffects": false` only)
- `apps/site/src/components/playground/napl-playground.tsx` (switch the
  constants import to a leaf subpath ONLY if the package already exposes one;
  otherwise leave the barrel import — the sideEffects flag is the fix)

**Out of scope**:
- `source.config.ts` MDX/shiki build pipeline (already allowlisted).
- Any change to WHAT languages render — the allowlist must cover exactly the
  current need: typescript, javascript, json, toml, rust, yaml.
- `packages/napl-editor/src/**` code (no source changes there in this plan).

## Handoff (no git)

Repository policy (AGENTS.md): executors NEVER stage or commit — the
orchestrator verifies and commits with explicit-path staging. Do not run
`git add`, `git commit`, `git stash`, `git checkout`, `git reset`, or
`git clean`. Leave all changes in the working tree and list every
changed/created/deleted path in your final report, together with the
verification outputs and before/after numbers this plan asks for.

## Steps

### Step 1: Find every runtime shiki entry point

`grep -rn "DynamicCodeBlock\|dynamic-codeblock\|createHighlighter\|bundledLanguages" apps/site/src packages/napl-editor/src`
Expect: the napl-example fallback plus possibly the mdx components file. List
what you find in the commit message.

**Verify**: the list is closed (every hit accounted for in this plan's edits).

### Step 2: Constrain the highlighter to the allowlist

Create a site-local wrapper (e.g.
`apps/site/src/components/ui/code-block.tsx`) that:
1. Builds an allowlisted highlighter with `createShikiFactory` /
   `createHighlighter({langs: ['typescript', 'javascript', 'json', 'toml', 'rust', 'yaml'], ...})`
   from `fumadocs-core/highlight/shiki` (module-level singleton factory).
2. Renders `DynamicCodeBlock` imported from
   `fumadocs-ui/components/dynamic-codeblock.core` (the PUBLIC export omits
   `highlighter` — verified, see Current state), passing
   `highlighter={<the factory function>}` (the
   `() => HighlighterCore | PromiseLike<HighlighterCore>` form) and the
   REQUIRED `options` prop carrying the current shiki options plus
   `fallbackLanguage` so unknown languages FALL BACK to plain-text-safe
   rendering, never throw (the current code maps unknown extensions to
   `yaml`, which stays the safe default).
3. Switch `napl-example-fallback.tsx` (and any other runtime
   `DynamicCodeBlock` usage found in Step 1) to the wrapper.

Use ONLY these library APIs; do not hand-roll a highlighter or patch the
package.

**Verify**: `pnpm --filter site build` → exit 0, then the Grammar check command → no output, and `ls apps/site/dist/client/assets | grep -c '\-.*\.js'` shows the client chunk count dropped materially (record before/after in the commit message).

### Step 3: `sideEffects: false` on the editor package

Add `"sideEffects": false` to `packages/napl-editor/package.json` (top level,
next to `"type"`). This is accurate only if no module in the package executes
import-time side effects; check for CSS imports in `src/index.ts` and any
`*.css` import chains — if `styles.css` is imported by package source (not by
the consumer), list the CSS file in the sideEffects array instead:
`"sideEffects": ["*.css"]`.

**Verify**: `pnpm --filter site build` → exit 0; `pnpm --filter site test` →
pass (e2e catches missing editor styles); playground still styled in the e2e
screenshots (tutorial journey test).

### Step 4: Full battery

`pnpm --filter site typecheck && pnpm --filter site test && pnpm lint`.

**Verify**: all exit 0.

## Test plan

No new tests: rendering behavior is pinned by the existing e2e suites
(docs-surface, napl-example, tutorial journey). The done criteria's grep on
dist is the regression gate for the grammar catalog; plan 006 turns that into
a permanent numeric gate.

## Done criteria

- [ ] `ls apps/site/dist/client/assets | grep -E 'emacs-lisp|cpp-|wolfram'` → empty
- [ ] Client dist chunk count and `du -sh apps/site/dist/client` decreased; delta recorded in commit message
- [ ] `pnpm --filter site test` exits 0
- [ ] `packages/napl-editor/package.json` carries an accurate `sideEffects` declaration
- [ ] `pnpm exec fallow audit --changed-since main --format json` → nothing flagged INTRODUCED
- [ ] Screenshots at 1440x900 AND 1280x720 in BOTH themes for: a docs page with highlighted code and a napl-example fallback — each actually inspected and listed in the report
- [ ] No files outside scope modified; `plans/README.md` updated

## STOP conditions

- The installed .d.ts no longer matches the prop shapes quoted in Current
  state (a fumadocs-ui upgrade landed since 16.12.0 was verified) — report
  the actual surface; do not fork or patch the package.
- After Step 3, any page loses editor styling (e2e screenshot/theme test
  failures) — report which CSS import chain broke instead of reverting to no
  declaration silently.
- A language outside the allowlist actually reaches the RUNTIME
  `DynamicCodeBlock` path. Scope the check to that pipeline only: the inputs
  are filenames mapped through `LANG_BY_EXTENSION` in
  `napl-example-fallback.tsx` (plus any other runtime usage Step 1 found) —
  NOT the MDX fences in `apps/site/content`, which go through the separate
  build-time `source.config.ts` pipeline (out of scope, already
  allowlisted). If a runtime input needs a language beyond the six, extend
  the allowlist and note it, or STOP if the list balloons past ~10.

## Maintenance notes

- Adding a new language to docs requires adding it to the allowlist — plan 006's
  client gate will flag the chunk delta if someone re-opens the catalog.
- Reviewer: verify unknown-language fallback renders plain text, not a crash.
