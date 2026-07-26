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
- `apps/site/src/components/tutorial/objective-bar.tsx` — ~53 LOC. Real
  dependency list (read from the file): `cn` from `@/lib/utils`, the
  `CheckResult` type from `@napl-lang/editor`, three `lucide-react` icons
  (`Check`, `CircleDashed`, `Sparkles`), and fumadocs theme utility classes
  (`text-fd-*`, `bg-fd-card`) that the consuming app's CSS provides. Imported by
  `apps/site/src/components/replay/replay-playground.tsx:26` —
  `import {ObjectiveBar} from '@/components/tutorial/objective-bar'`.
- Prompt-file / alias logic appears in several places, but they are NOT one
  rule implemented five times. Verified semantics per site:
  - `apps/site/src/components/replay/replay-playground-store.ts:41` — decides
    whether a filename is a prompt file (the genuine `isPromptFile` rule).
  - `apps/site/src/components/napl-example/napl-example-impl.tsx:21` — the
    same decision, spelled with the escape `\u{1F9D1}` instead of the literal.
  - `apps/site/src/components/playground/tab-name.ts:5` — a different job:
    maps `.napl` to the 🧑 display alias AND `.mapl` to the 🤖 alias for tab
    labels.
  - `apps/site/src/server/tutorial-content.ts:77` — unrelated: strips `.txt`
    from nested tutorial asset names. NOT a prompt-file rule instance.
  - `apps/site/src/lib/tutorial.ts:16` (`promptFileName`) — selects a lesson
    file by its already-derived `language` field. NOT a prompt-file rule
    instance.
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
- The two genuine prompt-file-rule sites plus `tab-name.ts` (constants swap
  only; see Step 3)
- The import sites of `StaticEditor` and `ObjectiveBar` listed above
- `apps/site/src/server/tutorial-content.ts`, `apps/site/src/lib/tutorial.ts`
  (move the `TutorialStaticData` type down; see Step 4)
- `apps/site/src/lib/layout.shared.tsx` (relocate; see Step 5)

**Out of scope** (do NOT touch):
- Any behavior change in the moved components: this plan is re-homing only,
  byte-identical JSX/logic wherever possible.
- `apps/site/src/lib/utils.ts` (`cn` stays app-side; ruling for the moved
  `ObjectiveBar`: `packages/napl-editor` has NO class util (verified), so add
  `clsx` to the package's dependencies and swap the `cn` import for `clsx` —
  the component's classes are conditional joins, no tailwind-merge semantics
  needed. Everything else in the file stays byte-identical).
- The `components/theme` ↔ `server/session` coupling (that seam is handled in
  plan 005's theme section).
- Anything under `src/` (repo root) or `rust/` — that is the language
  toolchain, a concurrent campaign owns it.

## Handoff (no git)

Repository policy (AGENTS.md): executors NEVER stage or commit — the
orchestrator verifies and commits with explicit-path staging. Do not run
`git add`, `git commit`, `git stash`, `git checkout`, `git reset`, or
`git clean`. Leave all changes in the working tree and list every
changed/created/deleted path in your final report, together with the
verification outputs and before/after numbers this plan asks for.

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

Ownership ruling (maintainer-reviewed): `ObjectiveBar` moves into
`@napl-lang/editor` even though it uses fumadocs theme tokens — it consumes
`CheckResult`, which this package defines, and the `text-fd-*`/`bg-fd-card`
classes stay unchanged as a documented token contract: the consuming app
provides those tokens via its own CSS (no new .css files in the package).

Move `apps/site/src/components/tutorial/objective-bar.tsx` to
`packages/napl-editor/src/objective-bar.tsx`. Add `lucide-react` and `clsx`
to `packages/napl-editor/package.json` dependencies; swap the `cn` import for
`clsx` (see Scope ruling). Keep the JSX and class strings byte-identical.
Export it from the barrel. Update the two import sites
(`replay-playground.tsx:26` and the tutorial component that renders it — find
with `grep -rn "ObjectiveBar" apps/site/src`).

**Verify**: `grep -rn "tutorial/objective-bar" apps/site/src` → no matches; both typechecks exit 0.

### Step 3: Shared prompt-file helper (scoped to the two real instances)

Create `packages/napl-editor/src/prompt-file.ts` exporting:
- `isPromptFile(name: string): boolean` — `.napl` extension or the alias code
  points, written as the literal emoji 🧑 / 🤖 (derive the exact matching
  logic from `replay-playground-store.ts:41`).
- Two exported alias constants for 🧑 and 🤖.

Export from the barrel. Replace exactly TWO implementations with the helper:
`replay-playground-store.ts:41` and `napl-example-impl.tsx:21` (this kills
the `\u{1F9D1}` vs literal drift). Rewrite
`components/playground/tab-name.ts` to import the two alias constants in
place of its own literals; its `.napl`/`.mapl` mapping logic stays where it
is. Do NOT touch `server/tutorial-content.ts:77` or `lib/tutorial.ts:16` —
their logic is different (see Current state).

**Verify**: `grep -rn "1F9D1\|🧑\|🤖" apps/site/src --include="*.ts" --include="*.tsx"` → no remaining literals or escapes outside imports of the shared constants; both typechecks exit 0.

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

**Verify**: `grep -rn "@/components" apps/site/src/lib` → no matches. `find apps/site/src/lib -name '*.tsx'` → empty output (do not use a shell glob; zsh errors on zero matches before `ls` runs).

### Step 6: Format, lint, full site suite

Run `pnpm exec oxfmt --write .` then `pnpm lint` then `pnpm --filter site test`.

**Verify**: all exit 0. The e2e suite is the behavior gate for the moved components (pixel parity is e2e-guarded).

## Test plan

No new tests: this plan moves code without behavior change, and the existing
e2e suite (`apps/site/test/e2e/*.it.test.ts`, run inside `pnpm --filter site
test`) already pins playground, rendered-doc, tutorial, and replay behavior.
If any moved file loses its existing unit coverage path
(`packages/napl-editor` keeps its tests under `packages/napl-editor/tests` —
that directory exists; there is no `test/` dir), move the corresponding test
file along with it.

## Done criteria

- [ ] `pnpm --filter site typecheck` and `pnpm --filter @napl-lang/editor typecheck` exit 0
- [ ] `pnpm --filter site test` exits 0
- [ ] `pnpm lint` exits 0
- [ ] `grep -rn "playground/static-editor\|tutorial/objective-bar" apps/site/src` → no matches
- [ ] `grep -rn "@/components" apps/site/src/lib apps/site/src/server` → no matches
- [ ] The 🧑 / 🤖 code points appear in exactly one source module outside `content/` and fixtures: `packages/napl-editor/src/prompt-file.ts`
- [ ] `pnpm exec fallow audit --changed-since main --format json` → nothing flagged INTRODUCED
- [ ] Screenshots at 1440x900 AND 1280x720 in BOTH themes for: the landing hero, one rendered-doc page, one tutorial lesson, the replay surface — each actually inspected and listed in the report (curl/status codes are not UI evidence)
- [ ] No files outside the in-scope list are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- The two Step 3 sites (`replay-playground-store.ts:41`,
  `napl-example-impl.tsx:21`) disagree on semantics, not just spelling.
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
