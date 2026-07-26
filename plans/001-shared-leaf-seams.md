# Plan 001: Extract the shared leaves that block the site package split

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat fa042ce..HEAD -- apps/site/src packages/napl-editor/src`
> If any in-scope file changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: M
- **Risk**: LOW
- **Depends on**: none
- **Category**: tech-debt
- **Planned at**: commit `fa042ce`, 2026-07-26

## Why this matters

The site is being split into private workspace packages (plan 005). Three code
leaves are currently imported ACROSS the future package boundaries, so no
feature package can be extracted cleanly until they move to a shared home:
`StaticEditor` (imported by playground, rendered-doc, and tutorial),
`ObjectiveBar` (imported by replay FROM tutorial), and the "is this a prompt
file" rule (re-implemented in five places, already drifted between two
spellings of the same emoji code point). Additionally, `server/` and `lib/`
reach UP into `components/`, which would force server code into UI packages.

## Current state

- `apps/site/src/components/playground/static-editor.tsx` — read-only CodeMirror
  view. Imported by:
  - `apps/site/src/components/rendered-doc/blocks.tsx:5` — `import {StaticEditor} from '@/components/playground/static-editor'`
  - `apps/site/src/components/rendered-doc/directive-chip.tsx:3` — same import
  - `apps/site/src/components/tutorial/tutorial-playground-static.tsx:20` — same import
- `apps/site/src/components/tutorial/objective-bar.tsx` — ~53 LOC, depends only
  on `cn` (from `@/lib/utils`) and the `CheckResult` type from
  `@napl-lang/editor`. Imported by
  `apps/site/src/components/replay/replay-playground.tsx:26` —
  `import {ObjectiveBar} from '@/components/tutorial/objective-bar'`.
- Prompt-file identity rule (`.napl` extension or the 🧑 / 🤖 alias code
  points) is implemented independently in FIVE places:
  - `apps/site/src/components/replay/replay-playground-store.ts:41`
  - `apps/site/src/components/napl-example/napl-example-impl.tsx:21`
  - `apps/site/src/components/playground/tab-name.ts:5`
  - `apps/site/src/server/tutorial-content.ts:77`
  - `apps/site/src/lib/tutorial.ts:16` (`promptFileName`)
  One variant uses the escape `\u{1F9D1}`, another the literal `🧑`.
- Upward layer violations (lower layer importing a component):
  - `apps/site/src/server/tutorial-content.ts:10` —
    `import type {TutorialStaticData} from '@/components/tutorial/tutorial-playground-static'`
  - `apps/site/src/lib/layout.shared.tsx:3` — imports the `SiteThemeToggle`
    component (this is the only `.tsx` in `lib/`)
  - `apps/site/src/lib/system-theme.ts:2` — imports a type from
    `@/components/theme/theme-context`
- `packages/napl-editor` — the workspace package that already owns the editor
  surface (exports `PlaygroundShell`, `createReplayEngine`, `CheckResult`,
  playground chrome class constants from `src/playground-classes.ts`). Its
  `src/index.ts` is the barrel. This package is the natural home for
  `StaticEditor` and the prompt-file rule.

Repo conventions that apply (from AGENTS.md, enforced by lint):
- Zero code comments. Functions, not classes. Named exports. Kebab-case
  filenames. No em dashes anywhere including string literals. TypeScript only.
- Emoji are banned EXCEPT the two NAPL alias code points U+1F9D1 and U+1F916 —
  the prompt-file helper is exactly where those live.
- Formatting: `pnpm exec oxfmt --write .` from the repo root; lint gate is
  `pnpm lint` at the root.

## Commands you will need

| Purpose   | Command (run at repo root unless noted)      | Expected on success |
|-----------|----------------------------------------------|---------------------|
| Install   | `pnpm install`                               | exit 0              |
| Typecheck site | `pnpm --filter site typecheck`          | exit 0              |
| Typecheck editor | `pnpm --filter @napl-lang/editor typecheck` | exit 0        |
| Site tests | `pnpm --filter site test`                   | all pass (runs a full vite build first; slow) |
| Lint      | `pnpm lint`                                  | exit 0              |

## Scope

**In scope** (the only files you should modify):
- `packages/napl-editor/src/` — add `static-editor.tsx`, `objective-bar.tsx`,
  `prompt-file.ts`; export them from `src/index.ts`
- `apps/site/src/components/playground/static-editor.tsx` (delete after move)
- `apps/site/src/components/tutorial/objective-bar.tsx` (delete after move)
- The five prompt-file-rule sites listed above (switch to the shared helper)
- The import sites of `StaticEditor` and `ObjectiveBar` listed above
- `apps/site/src/server/tutorial-content.ts`, `apps/site/src/lib/tutorial.ts`
  (move the `TutorialStaticData` type down; see Step 4)
- `apps/site/src/lib/layout.shared.tsx` (relocate; see Step 5)

**Out of scope** (do NOT touch):
- Any behavior change in the moved components: this plan is re-homing only,
  byte-identical JSX/logic wherever possible.
- `apps/site/src/lib/utils.ts` (`cn` stays; the moved `ObjectiveBar` should
  take a `className` prop or use the editor package's own class util if one
  exists — check `packages/napl-editor/src` for an existing `cn`/`clsx` use
  and match it).
- The `components/theme` ↔ `server/session` coupling (that seam is handled in
  plan 005's theme section).
- Anything under `src/` (repo root) or `rust/` — that is the language
  toolchain, a concurrent campaign owns it.

## Git workflow

- Branch: `advisor/001-shared-leaf-seams`
- Commit style (from `git log`): lowercase `site: <summary>` prefix, e.g.
  `site: move shared leaves into napl-editor (plan 001)`
- Do NOT push or open a PR unless the operator instructed it.

## Steps

### Step 1: Move `StaticEditor` into `packages/napl-editor`

Move `apps/site/src/components/playground/static-editor.tsx` to
`packages/napl-editor/src/static-editor.tsx`. Update its imports to
package-internal relative paths (it already consumes CodeMirror pieces the
package owns). Export `StaticEditor` from `packages/napl-editor/src/index.ts`.
Update the four site import sites (playground internals plus the three files
listed in Current state) to `import {StaticEditor} from '@napl-lang/editor'`.
Delete the site file.

**Verify**: `pnpm --filter @napl-lang/editor typecheck && pnpm --filter site typecheck` → both exit 0. `grep -rn "playground/static-editor" apps/site/src` → no matches.

### Step 2: Move `ObjectiveBar` next to the replay surface it serves

Move `apps/site/src/components/tutorial/objective-bar.tsx` to
`packages/napl-editor/src/objective-bar.tsx` (it consumes `CheckResult`, which
this package defines). Export it from the barrel. Update the two import sites
(`replay-playground.tsx:26` and the tutorial component that renders it — find
with `grep -rn "ObjectiveBar" apps/site/src`).

**Verify**: `grep -rn "tutorial/objective-bar" apps/site/src` → no matches; both typechecks exit 0.

### Step 3: Single `isPromptFile` / `promptFileName` helper

Create `packages/napl-editor/src/prompt-file.ts` exporting `isPromptFile(name: string): boolean`
and `promptFileName(module: string): string`. Derive the logic from the five
existing sites; they must agree on: `.napl` extension, and the two alias code
points U+1F9D1 and U+1F916 (write them as the literal emoji, matching the
majority of sites). Export from the barrel. Replace all five implementations
with imports of the shared helper. If any of the five sites' logic genuinely
differs beyond spelling (different matching semantics), STOP and report the
difference instead of unifying.

**Verify**: `grep -rn "1F9D1\|🧑" apps/site/src --include="*.ts" --include="*.tsx"` → only imports/usages of the shared helper remain (no local re-implementations); both typechecks exit 0.

### Step 4: Break the server→component type import

Move the `TutorialStaticData` type from
`apps/site/src/components/tutorial/tutorial-playground-static.tsx` into
`apps/site/src/lib/tutorial.ts` (the lib layer both sides already import).
Update `tutorial-playground-static.tsx` and `server/tutorial-content.ts:10` to
import it from there.

**Verify**: `grep -rn "components/" apps/site/src/server` → no matches.

### Step 5: Relocate `layout.shared.tsx` out of `lib/`

Move `apps/site/src/lib/layout.shared.tsx` to
`apps/site/src/components/layout.shared.tsx` and update its importers (find
with `grep -rn "lib/layout.shared" apps/site/src`). Also move the type-only
upward import in `lib/system-theme.ts:2`: relocate the imported type into
`lib/system-theme.ts` itself or a `lib/` module, so `lib/` no longer imports
from `components/`.

**Verify**: `grep -rn "@/components" apps/site/src/lib` → no matches. `ls apps/site/src/lib/*.tsx` → no files.

### Step 6: Format, lint, full site suite

Run `pnpm exec oxfmt --write .` then `pnpm lint` then `pnpm --filter site test`.

**Verify**: all exit 0. The e2e suite is the behavior gate for the moved components (pixel parity is e2e-guarded).

## Test plan

No new tests: this plan moves code without behavior change, and the existing
e2e suite (`apps/site/test/e2e/*.it.test.ts`, run inside `pnpm --filter site
test`) already pins playground, rendered-doc, tutorial, and replay behavior.
If any moved file loses its existing unit coverage path
(`packages/napl-editor` has its own tests under `packages/napl-editor/test` —
check), move the corresponding test file along with it.

## Done criteria

- [ ] `pnpm --filter site typecheck` and `pnpm --filter @napl-lang/editor typecheck` exit 0
- [ ] `pnpm --filter site test` exits 0
- [ ] `pnpm lint` exits 0
- [ ] `grep -rn "playground/static-editor\|tutorial/objective-bar" apps/site/src` → no matches
- [ ] `grep -rn "@/components" apps/site/src/lib apps/site/src/server` → no matches
- [ ] Exactly one implementation of the prompt-file rule exists (in `packages/napl-editor/src/prompt-file.ts`)
- [ ] No files outside the in-scope list are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- The five prompt-file sites disagree on semantics, not just spelling (Step 3).
- `StaticEditor` turns out to import site-only modules (e.g. `@/lib/fixtures`)
  that cannot move into the package — report the dependency instead of copying
  site code into the package.
- Any e2e test fails after a move and the fix would require changing component
  behavior rather than an import path.
- The repo shows heavy uncommitted churn under `src/` or `rust/` — that is the
  concurrent toolchain campaign; NEVER stage, commit, or revert those paths.

## Maintenance notes

- Plan 005 (package split) assumes these seams are done; its boundary table
  references the new import paths.
- Reviewer should scrutinize: the moved `StaticEditor`'s CSS/theme imports
  (the editor package owns its dark-theme palette; the site must not re-inject
  styles), and that `prompt-file.ts` is the ONLY place the two emoji code
  points appear outside content.
- Deferred: the `components/theme` ↔ `server/session` seam (plan 005).
