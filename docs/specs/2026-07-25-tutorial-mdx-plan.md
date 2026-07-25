# Tutorial MDX consolidation plan

Date: 2026-07-25. Status: rev 3, CONVERGED. Rev 1 review: codex RETHINK, 11 findings (`tutorial-mdx-codex-r1.txt`), all folded into rev 2 (runtime data boundary redesigned: serializable metadata projection, generated catalog stays, per-lesson fixture JSON stays; editor check-schema extraction declared prerequisite; both schema enforcement points verified). Rev 2 review: codex SOUND-WITH-FIXES, 4 findings (`tutorial-mdx-codex-r2.txt`), all applied in rev 3 (prerequisite scope honest, runtime projection schema, fumadocs parser reuse, binding payload type + join integrity test). Owner surface: apps/site plus the editor-package prerequisite (declared below). Parent: docs/specs/2026-07-25-tutorial-curriculum-plan.md (rev 5, approved, binding for check kinds, fixture schema, recording, CI replay; this plan changes the authoring container and site runtime plumbing only).

## Directive

Maintainer: EVERY part of the tutorial is an MDX file; lessons automatically load the playground component; use the full power of MDX. Verified against current fumadocs-mdx documentation (2026-07-25): `defineDocs` collections accept a zod `schema` (`pageSchema.extend({...})`) validated at content-build time, and custom frontmatter fields are merged onto `page.data`, typed. The custom `**/lesson.mdx` glob and the TanStack Start client-loader join are already proven by the shipped route.

## Current state (investigated 2026-07-25, corrected by review)

- A lesson is a directory `apps/site/content/tutorial/<nn-id>/` holding `lesson.mdx` (prose), `manifest.yaml` (metadata, zod-validated privately in the build script), `files/` (starter trees), `solution/`.
- `lesson.mdx` already renders through the fumadocs pipeline with the shared MDX registry (`NaplExample` et al. work in lesson prose today). The collection declares no frontmatter schema.
- Runtime data flows TWO ways, and both stay: `tutorial-index.gen.ts` is the client-safe lesson CATALOG (lookup, 404, prev/next, rail, sheet, counts, first-incomplete redirect; `tutorialSource` is server-only, so client components need this catalog); per-lesson JSON under `src/fixtures/tutorial/` is the lazy fixture PAYLOAD, loaded via `import.meta.glob` and code-split per lesson.
- The zod check schema is duplicated privately in `build-tutorial.ts`; `@napl-lang/editor` exports only the `TutorialCheck` TS type. Curriculum rev 5 calls the check kinds a closed, editor-owned schema; today that ownership is nominal.

## Prerequisite step (small, before the consolidation lands)

**Editor check-schema extraction**, honestly scoped (it is more than one export): move the runtime zod check schema into `@napl-lang/editor`; add `zod` to the editor package's runtime `dependencies` (it currently belongs to the site; relying on workspace hoisting would ship an undeclared dependency); export the schema from `src/index.ts`; replace the handwritten `TutorialCheck` union with `z.infer` of it; add schema parse tests plus a type-equivalence assertion; update the lockfile; repoint `build-tutorial.ts` at the import. Without this the shared-schema promise recreates today's drift risk. Ships as its own reviewed commit.

## Design

One principle: **the MDX file IS the lesson**: its frontmatter is the single AUTHORED source of every lesson fact. Generated artifacts (catalog, fixture JSON) remain, but they are projections of MDX plus fixture trees, never hand-maintained.

1. **Frontmatter merge**: every `manifest.yaml` field moves into `lesson.mdx` YAML frontmatter (id, part, partTitle, order, objective, engine, files, checks, notes, joining title and description). `manifest.yaml` is deleted. `files/` and `solution/` stay real on-disk trees referenced by name: starter and solution content are fixtures for the recording harness and must remain real files.
2. **One schema, two enforcement points**: the manifest schema lives in `src/lib/tutorial-schema.ts` (importing the check schema from `@napl-lang/editor` per the prerequisite). `source.config.ts` gives the tutorial collection `schema: pageSchema.extend(...)` from it, so fumadocs validates at content-build time; `build-tutorial.ts` validates the SAME frontmatter with the same zod object. Parsing parity by CONSTRUCTION, not by fallback: the builder replaces its regex-plus-yaml extraction with the exported fumadocs parser (`fumadocs-core/content/md/frontmatter`), so builder and collection share one parsing mechanism. The parity corpus (valid, malformed, BOM, delimiter and empty-document edge cases) remains, comparing PARSED VALUES and errors, not mere acceptance.
3. **Automatic playground**: unchanged mount point (sticky rail, two-pane principle), driven end to end by frontmatter: a lesson exists, therefore its playground loads.
4. **Serialization boundary (explicit, runtime-enforced)**: the server loader never returns `page.data` (fumadocs entries carry `body`, `_exports`, methods). It constructs a plain metadata object (id, part, partTitle, order, title, objective, engine, completeOnVisit) PROJECTED FROM validated `page.data`, parses it through a runtime zod schema `tutorialRouteMetadataSchema` in `tutorial-schema.ts` (a TS type alone cannot guarantee serializability), asserts its identity and order fields EQUAL the catalog entry used for the lookup (frontmatter/catalog drift becomes a loud server error, not silent divergence), and returns `{metadata, path}`.
5. **The generated catalog stays**: `tutorial-index.gen.ts` remains the client-safe navigation catalog (ordered lesson metadata, `(part, order)` sorted), now DERIVED from MDX frontmatter by `build-tutorial.ts`. Rail, sheet, index redirect, prev/next, 404 lookup keep consuming it unchanged.
6. **Per-lesson fixture JSON stays, with a BINDING narrowed shape**: `src/fixtures/tutorial/<id>.json` remains the lazy payload, exactly `{files, checks, solution, replay}` (runtime checks with build-only `justification` stripped as today). `notes` and `engine` are explicitly EXCLUDED (notes lands nowhere; engine lives in the catalog, however tempting it is to retain for replay wiring). Code-splitting is preserved; no replay graph enters the shared bundle. `TutorialLessonData` narrows to match: fixture JSON is payload, catalog is identity. Join integrity is tested as a generated-artifact test: every catalog id has exactly one fixture file, no orphan fixtures exist, and replay presence in each fixture agrees with the catalog's `engine`.
7. **Field destination table (binding)**:

| Field | Authored in | Lands in |
|---|---|---|
| id, part, partTitle, order, title, objective, engine | lesson.mdx frontmatter | catalog + route metadata projection |
| description | lesson.mdx frontmatter | collection only (SEO/meta) |
| files (name, language) | lesson.mdx frontmatter | fixture JSON (joined with tree content) |
| checks | lesson.mdx frontmatter | fixture JSON, `justification` stripped at build |
| notes | lesson.mdx frontmatter | nowhere (author-only) |
| completeOnVisit | derived (empty checks) | catalog + projection |
| starter/solution content | files/, solution/ trees | fixture JSON |
| replay fixture | recorded artifacts | fixture JSON |

8. **MDX power in the body**: full registry available; inline `NaplExample` embeds allowed where prose wants a throwaway editor; no speculative new components.
9. **YAML safety, mechanical**: the migration serializes merged frontmatter with the `yaml` package (never string concatenation); regression fixtures cover colon, hash, apostrophe, regex pattern, multiline note; authoring guidance requires quoting free-form scalars. Schema validation at content build makes the site-500 class a build failure, not a runtime 500.
10. **Out of scope, unchanged**: check kind semantics, fixture schema, recording harness, progress store, objective checker, e2e infrastructure. **Recorded gap, not owned here**: the CI validator does not yet implement curriculum rev 5 deterministic-stage replay (it validates structure, hashes, contract versions only); that obligation belongs to the curriculum plan's T1 recording preconditions, and this plan's battery does NOT claim curriculum conformance.

## Migration inventory (complete)

- Four shipped lessons: manifest fields merged into lesson.mdx frontmatter (yaml-serialized), manifests deleted.
- `build-tutorial.ts`: frontmatter input parsing, catalog derivation, fixture-JSON metadata removal, manifest.yaml tripwire (hard error if any remains).
- `verify-replay-build.ts` and every script or test that MANUFACTURES tutorial content: synthetic fixtures switch from writing manifest.yaml to writing lesson.mdx frontmatter.
- Route: metadata projection per design point 4; rail/sheet/index unchanged against the catalog.
- `TutorialLessonData` narrowing in `src/lib/tutorial.ts` and consumers.

Rendered-output equivalence is expected only against the CURRENT shipped lessons; the immediately following T1 migration changes lesson content per curriculum rev 5 (tests: removal, local-model promise wording). Approving this consolidation is not approving rev 5 completion.

## Verification

- `pnpm --filter site build:tutorial` green; catalog and fixture JSON diffs match the destination table exactly.
- Both enforcement points exercised: site typecheck (runs fumadocs-mdx) AND a production site build; plus one malformed-frontmatter negative case failing the content build; plus a type-level assertion that custom fields are typed on `page.data`.
- SSR direct-load tests: a valid lesson URL and an unknown lesson (404) server-rendered.
- Browser-loader path parity: client loader `path` equals the collection glob key for every lesson.
- Site vitest green; tutorial e2e green unchanged; one new e2e spec: lesson body renders an MDX registry component, role locators.
- `pnpm lint`, `pnpm lint:content`, `pnpm format` clean; screenshots 2 widths x 2 themes, visually inspected.

## Sequencing

Prerequisite editor-schema commit, then the consolidation slice, both BEFORE T1 authoring (12 new lessons born single-file MDX). Site lane, serial with other site slices; parallel-safe with the store campaign. Implementer: napl-site-ui.

## Open questions (maintainer)

1. `completeOnVisit` stays implicit (empty checks array)? Recommend yes.
2. `notes` kept as author-only frontmatter? Recommend yes.
3. Inline `NaplExample` embeds in lesson prose at authors' discretion? Recommend yes.
