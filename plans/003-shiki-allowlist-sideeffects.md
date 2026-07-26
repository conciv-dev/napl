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
- fumadocs-ui version: `^16.10.2` (`apps/site/package.json:35`). fumadocs
  supports supplying a custom highlighter/langs to its code-block pipeline;
  find the exact API for THIS version in
  `node_modules/fumadocs-ui/dist/components/dynamic-codeblock.*` (read the
  props) rather than assuming docs.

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
- `DynamicCodeBlock` accepts an `options` prop that passes through shiki
  options (themes, components, and other Shiki options).

Confirm the exact prop names against the INSTALLED version's .d.ts (fumadocs-ui
16.10.x) before writing code; the docs above define the intended mechanism,
the .d.ts defines this version's spelling.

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

## Git workflow

- Branch: `advisor/003-shiki-allowlist`
- Commit style: `site: shiki language allowlist + editor sideEffects flag (plan 003)`
- Do NOT push or open a PR unless the operator instructed it.

## Steps

### Step 1: Find every runtime shiki entry point

`grep -rn "DynamicCodeBlock\|dynamic-codeblock\|createHighlighter\|bundledLanguages" apps/site/src packages/napl-editor/src`
Expect: the napl-example fallback plus possibly the mdx components file. List
what you find in the commit message.

**Verify**: the list is closed (every hit accounted for in this plan's edits).

### Step 2: Constrain the highlighter to the allowlist

Read the installed `DynamicCodeBlock` component's props
(`node_modules/fumadocs-ui/dist/components/dynamic-codeblock.d.ts`). Restrict
languages to `['typescript', 'javascript', 'json', 'toml', 'rust', 'yaml']`
using the documented fumadocs mechanism (see Suggested executor toolkit):
prefer a custom highlighter built via `createShikiFactory` /
`createHighlighter({langs: [...]})` from `fumadocs-core/highlight/shiki`,
wired through `DynamicCodeBlock`'s `options` prop; set `fallbackLanguage` so
unknown languages FALL BACK to plain-text-safe rendering, never throw (the
current code maps unknown extensions to `yaml`, which stays the safe
default). Use ONLY these library APIs; do not hand-roll a highlighter or
patch the package.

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
- [ ] No files outside scope modified; `plans/README.md` updated

## STOP conditions

- The installed fumadocs-ui version exposes NO way to restrict the language
  set on its dynamic code block (checked in the actual .d.ts) — report the
  API surface you found; do not fork or patch the package.
- After Step 3, any page loses editor styling (e2e screenshot/theme test
  failures) — report which CSS import chain broke instead of reverting to no
  declaration silently.
- A doc page in `apps/site/content` actually renders a language outside the
  allowlist (search fenced code blocks:
  `grep -rEoh '^\x60{3}[a-z-]+' apps/site/content | sort -u`) — extend the
  allowlist to the real content need and note it, or STOP if the list balloons
  past ~10 languages.

## Maintenance notes

- Adding a new language to docs requires adding it to the allowlist — plan 006's
  client gate will flag the chunk delta if someone re-opens the catalog.
- Reviewer: verify unknown-language fallback renders plain text, not a crash.
