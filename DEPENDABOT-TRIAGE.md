# Dependabot triage and fix ledger

Repo: conciv-dev/napl. Worktree branch: worktree-agent-adba4c9bb026f674c.
Scan: 14 open alerts (2 critical, 4 high, 8 moderate) fetched via
`gh api repos/conciv-dev/napl/dependabot/alerts --paginate`.

The alerts span three manifests:

- `pnpm-lock.yaml` (the pnpm workspace: docs site, vscode extension, packages)
- `.napl/src/typescript/package-lock.json` (npm sub-project "greeting", a NAPL
  generated target, outside the pnpm workspace)
- `examples/todo-app/.napl/src/react/package-lock.json` (npm sub-project
  "todo-app", a NAPL generated target, outside the pnpm workspace)

## All 14 alerts

| # | package | severity | direct/transitive | reachable? | action taken | verification |
|---|---------|----------|-------------------|------------|--------------|--------------|
| 11 | esbuild | medium | direct (devDep of apps/vscode) | No: build.ts calls esbuild `build()`, never `serve()`; the dev-server CORS path is never invoked | BUMP apps/vscode esbuild `^0.24.0` -> `^0.25.0` (resolves 0.24.2 -> 0.25.12) | install clean; vscode bundle rebuilt OK (781.8kb) |
| 12 | sharp | high | transitive (miniflare -> wrangler + @cloudflare/vite-plugin -> site devDeps) | No: dev-only miniflare Images emulation; native build blocked (allowBuilds sharp:false); site deploys to Cloudflare Workers where sharp is not used | OVERRIDE `sharp@<0.35.0: '>=0.35.0'` (0.34.5 -> 0.35.3); miniflare pinned 0.34.5 exact, override wins | install clean; site client + SSR bundles build |
| 13 | brace-expansion | high | transitive (two paths) | No: minimatch globs are extension-internal patterns, not attacker input, so the ReDoS is not triggerable | 5.x path (minimatch@10.2.5 -> ts-morph -> shadcn -> site) ALREADY patched at 5.0.8 via ESM import. 2.x path (minimatch@5.1.9 -> vscode-languageclient -> vscode ext) stays at 2.1.2. Any override to 5.0.8 = **BLOCKED-INCOMPATIBLE** (see evidence below) | vscode bundle builds with brace-expansion 2.1.2 preserved; no override added |
| 14 | @hono/node-server | medium | transitive (@modelcontextprotocol/sdk -> shadcn -> site deps) | No: Windows-only serve-static path traversal; shadcn is a dev-time CLI; site deploys to Cloudflare Workers, not a Windows Node host | **OVERRIDE** `@hono/node-server@<2.0.5: '>=2.0.5'` (1.19.15 -> 2.0.11), maintainer-sanctioned major 1.x -> 2.x | install clean; site typecheck + client/SSR bundles PASS; consumer smoke PASS (see below) |
| 3 | vitest | critical | direct dev (.napl/src/typescript) | No: dev-only Vitest UI server; generated fixture outside the workspace; not built or tested in the root CI gate; never shipped | **ACCEPTED + MAINTAINER DECISION**: patched 3.2.6 is major (2.x -> 3.x) in generated code; durable fix belongs in the codegen target template | n/a (outside gate) |
| 4 | vite | high | transitive dev (.napl/src/typescript) | No: dev-server `fs.deny` bypass, Windows; generated fixture, dev-only, not shipped | ACCEPTED (major 5.x -> 6.4.3; codegen template) | n/a |
| 5 | vite | medium | transitive dev (.napl/src/typescript) | No: dev-server only | ACCEPTED (same as #4) | n/a |
| 2 | vite | medium | transitive dev (.napl/src/typescript) | No: dev-server only | ACCEPTED (same as #4) | n/a |
| 1 | esbuild | medium | transitive dev (.napl/src/typescript) | No: dev-server CORS; generated fixture, dev-only | ACCEPTED (via vite; codegen template) | n/a |
| 8 | vitest | critical | direct dev (examples/todo-app/.napl/src/react) | No: dev-only Vitest UI server; generated example app outside the workspace; never shipped | **ACCEPTED + MAINTAINER DECISION**: patched 3.2.6 is major (2.x -> 3.x); codegen template | n/a |
| 9 | vite | high | direct dev (examples/todo-app/.napl/src/react) | No: dev-server `fs.deny` bypass, Windows | ACCEPTED (major 5.x -> 6.4.3; codegen template) | n/a |
| 10 | vite | medium | direct dev (examples/todo-app/.napl/src/react) | No: dev-server only | ACCEPTED (same as #9) | n/a |
| 7 | vite | medium | direct dev (examples/todo-app/.napl/src/react) | No: dev-server only | ACCEPTED (same as #9) | n/a |
| 6 | esbuild | medium | transitive dev (examples/todo-app/.napl/src/react) | No: dev-server CORS | ACCEPTED (via vite; codegen template) | n/a |

GHSA ids: #11/#6/#1 GHSA-67mh-4wv8-2f99; #12 GHSA-f88m-g3jw-g9cj
(CVE-2026-33327, CVE-2026-33328, CVE-2026-35590, CVE-2026-35591); #13
GHSA-mh99-v99m-4gvg; #14 GHSA-frvp-7c67-39w9; #3/#8 GHSA-5xrq-8626-4rwp;
#9/#4 GHSA-fx2h-pf6j-xcff; #10/#5 GHSA-v6wh-96g9-6wx3; #7/#2 GHSA-4w7w-66w2-5vf9.

## brace-expansion (#13): BLOCKED-INCOMPATIBLE evidence

The dependency graph has two brace-expansion copies:

```
brace-expansion@2.1.2 -> minimatch@5.1.9 -> vscode-languageclient@9.0.1 -> napl (vscode ext)
brace-expansion@5.0.8 -> minimatch@10.2.5 -> @ts-morph/common -> ts-morph -> shadcn -> site
```

The site path is already on the patched 5.0.8 (consumed via ESM `import`).
The vscode path is on 2.1.2, consumed via CJS `require`:

- `minimatch@5.1.9/minimatch.js:19` does `const expand = require('brace-expansion')`
  and then calls `expand(pattern)`.
- brace-expansion@2.1.2 exports `module.exports = expandTop` (the module IS the
  callable function), so the require returns a function.
- brace-expansion@5.0.8 CJS build is transpiled ESM: `Object.defineProperty(exports,
  "__esModule", {value:true}); exports.expand = expand;`. The require returns a
  namespace object `{__esModule, expand, ...}`, which is NOT callable, so
  `expand(pattern)` throws "expand is not a function".

Forcing 2.1.2 -> 5.0.8 (blanket override) therefore breaks minimatch@5.1.9 inside
the esbuild-bundled CJS vscode extension. This is the exact regression from issue
#38 (the earlier 5.0.8 override was reverted). No override was added; the 5.x line
is already patched and the vscode path's ReDoS is not reachable (extension-internal
glob patterns, no attacker input).

## Fixes applied (this branch)

1. `deps: esbuild ^0.24.0 -> ^0.25.0 in apps/vscode (GHSA-67mh-4wv8-2f99)`
   Direct devDependency bump. Resolves esbuild 0.24.2 -> 0.25.12.
2. `deps: sharp 0.34.5 -> 0.35.3 via override (GHSA-f88m-g3jw-g9cj)`
   pnpm override in pnpm-workspace.yaml.
3. `deps: @hono/node-server 1.19.15 -> 2.0.11 via override (GHSA-frvp-7c67-39w9)`
   pnpm override in pnpm-workspace.yaml. Maintainer sanctioned the 1.x -> 2.x
   major under a "nothing breaks" bar (see #14 verification below).

All ran `pnpm install`; the lockfile passes the repo supply-chain policies.

## #14 @hono/node-server: major bump verification (nothing-breaks bar)

Maintainer sanctioned bumping the major as long as nothing breaks. Override
applied: `@hono/node-server@<2.0.5: '>=2.0.5'` (resolves 1.19.15 -> 2.0.11;
hono core peer 4.12.32 satisfies node-server 2.x `peerDependencies.hono ^4`).

- `pnpm i --frozen-lockfile`: exit 0, passes supply-chain policies.
- `pnpm --filter site typecheck`: PASS.
- `pnpm --filter site build`: client + SSR bundles PASS (prerender still 500s
  environmentally, unchanged and unrelated).
- Consumer API smoke: @hono/node-server 2.0.11 still exports
  `getRequestListener` (function) - the single symbol the MCP SDK imports
  (`streamableHttp.js:9 import { getRequestListener } from '@hono/node-server'`).
- Consumer load smoke: the MCP SDK `streamableHttp.js` loads under the linked
  hono 2.0.11 (exports `StreamableHTTPServerTransport`).
- CLI smoke: `shadcn --version` (4.14.1) and `shadcn mcp --help` (the command
  tree that wires the MCP SDK transport) run without error.

Nothing broke; the override is kept.

## CI lockfile drift fix (napl-lang binary optionalDeps)

CI was red on main at `pnpm i --frozen-lockfile` (ERR_PNPM_OUTDATED_LOCKFILE:
"5 dependencies were added"). `npm/napl-lang` declared its five `@napl-lang/binary-*`
optionalDependencies at exact `0.1.0`, but pnpm 11 defaults `link-workspace-packages`
to `false`, so an exact (non-`workspace:`) specifier resolves from the registry
instead of linking the workspace project. The binaries are unpublished (npm 404),
so the optional deps were silently skipped and never entered the lockfile importer
(`npm/napl-lang: {}`); `--frozen-lockfile` then saw the declared specifiers missing.

Fix: switch the five specifiers to the `workspace:*` protocol so pnpm links the
projects regardless of `link-workspace-packages`. Published shape is preserved:
`pnpm pack` of `npm/napl-lang` rewrites `workspace:*` back to exact `0.1.0` in the
packed `package.json` (verified), matching the oxc-style binary distribution. The
oxc reference (`npm/oxlint`) uses the alternative of an empty source
`optionalDependencies` with publish-time injection; the `workspace:` protocol is the
lower-churn fix here because the declarations already exist and pack-time rewrite
keeps them exact.

Verification: `rm -rf node_modules && pnpm i --frozen-lockfile` exits 0.

## Verification results

- `pnpm install`: clean, lockfile passes supply-chain policies.
- `pnpm --filter site typecheck`: PASS (fumadocs-mdx + tsc --noEmit, no errors).
- vscode extension bundle (`node --experimental-strip-types build.ts`): PASS,
  esbuild 0.25.12, dist/extension.js 781.8kb, brace-expansion 2.1.2 preserved.
- `pnpm --filter site build`: client bundle PASS (5972 modules) and SSR bundle
  PASS; fails only at the tanstack-start prerender crawl (HTTP 500 rendering route
  `/`). This is an SSR runtime/environmental failure in the prerender step, not a
  dependency-resolution or bundling failure, and is independent of these changes:
  the site's own esbuild is 0.28.1 (untouched) and sharp is a dev-only miniflare
  dep absent from the vite build/SSR graph. Both bundle phases that consume the
  changed deps passed.
- `pnpm lint`: FAILS, but only on pre-existing `oxfmt --check` format issues in
  three `apps/site/test/*` files that this branch never modified (present at the
  base commit; belong to concurrent work). The three files changed by this branch
  (apps/vscode/package.json, pnpm-workspace.yaml, pnpm-lock.yaml) are not flagged.

## Artifact-rebuild ledger

Artifacts whose embedded deps changed and that MUST be rebuilt after merge:

- **apps/vscode vscode extension** (`dist/extension.js` and the packaged `.vsix`
  from `vsce package`): bundles its deps via esbuild; esbuild bumped 0.24.2 ->
  0.25.12. The bundle was rebuilt in this worktree to verify, but `apps/vscode/dist`
  is gitignored and NOT committed. Rebuild and repackage after merge
  (`pnpm --filter napl build`) and republish, or it ships a stale bundle.

No shipped-artifact dep change from sharp: sharp is a dev-only miniflare
dependency and is not embedded in the site build output. The site is deployed via
`vite build && wrangler deploy`; a fresh deploy install picks up sharp 0.35.3
(dev-only) automatically. The npm binary shims (`npm/*`) had no changed deps.

## Alerts needing a maintainer decision

- **#14 @hono/node-server**: RESOLVED. Maintainer sanctioned the 1.x -> 2.x major;
  override applied and verified under the nothing-breaks bar (see section above).
- **#1-10 (npm sub-projects `.napl/src/typescript`, `examples/todo-app/.napl/src/react`)**:
  patched vitest (2 -> 3.2.6) and vite (5 -> 6.4.3) are major bumps in NAPL
  generated fixture apps that are regenerated by the toolchain. The durable fix
  belongs in the codegen target templates, not in a hand-edited lockfile.
  All are dev-only, dev-server-only advisories, unreachable in shipped artifacts.
