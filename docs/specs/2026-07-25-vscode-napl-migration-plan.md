# apps/vscode written in NAPL: the first real TypeScript-target application

Date: 2026-07-25. Status: rev 4 (rev 2 RETHINK, 9 findings addressed in rev 3; rev 3 codex verdict SOUND-WITH-FIXES, 3 execution fixes applied here). Sequenced after rust-final. Parallelism is governed by the conflict matrix below, not a blanket claim.

## The standard (maintainer, 2026-07-25)

The extension is done for real, via NAPL only: every production file in the shipped extension is generated from prompts. The only human-authored artifacts in apps/vscode are the .napl prompts, the project state the toolchain owns, and the TEMPORARY migration oracle (infrastructure, not extension code, deleted at the end). If a file cannot be produced from a prompt, that is a toolchain gap to fix, not a reason to hand-write. This now also follows from the repo-wide prompts-only directive (2026-07-25).

## Why this matters beyond the extension

selfhost proved the rust target with the toolchain as subject. This proves the TYPESCRIPT target on a real application: external host APIs (vscode, vscode-languageclient), an event-driven runtime, packaging (esbuild + vsce), a published artifact. It becomes the reference for what a real app written in NAPL looks like and feeds the tutorial and docs with authentic material.

## Batch zero: infrastructure first (r2 MED-5, MED-6)

Every gen runs `npx vitest run` in the generated tree, so the infrastructure must exist and be proven before any behavioral module generates:

1. Generate the package/build/test infrastructure prompts first: package.json (contributions, activation events, settings schema, engines.vscode, and PINNED devDependencies: vitest, esbuild, typescript, @types/vscode, vscode-languageclient, @vscode/vsce, @vscode/test-electron), tsconfig.json, vitest.config.ts (vscode alias to the generated mock), esbuild config, .vscodeignore, language-configuration.json, syntaxes/napl.tmLanguage.json, extension README.
2. Lockfile model (r3 HIGH-1): the generated package is NOT added to the pnpm workspace (pnpm-workspace.yaml globs apps/* only, and pnpm must never write through the locked generated boundary). It carries a STANDALONE lockfile at the generated root, committed, toolchain/build-artifact-owned exactly like the rust workspace's Cargo.lock (the established lockfiles-as-build-wiring precedent in the glue inventory), listed in the artifact inventory. The exact frozen install command, run in the generated root, is `pnpm install --frozen-lockfile`; batch zero proves it fails on any manifest/lockfile mismatch. Bare unpinned `npx` fetching floating versions is banned.
3. Prove infrastructure-only vitest execution, esbuild bundling, and vsce packaging BEFORE the first behavioral module.

Exact working directories (r2 MED-6): the extension root is `apps/vscode/.napl/src/typescript/`. Dependency install, vitest, esbuild, and vsce all run there. The external oracle runs from `apps/vscode/oracle/`. The packaged smoke runs from the repo root. Build outputs (`dist/`, `*.vsix`, `node_modules/`, test-electron downloads, VS Code profiles) are transient build artifacts: gitignored, allowed to appear without dirtying `napl status` (verified as part of batch zero: build steps write only unlocked paths).

## The vscode-mock spike (r2 HIGH-2, gate for everything after batch zero)

A TypeScript-target spike must prove the exact in-gen gate command `cd apps/vscode/.napl/src/typescript && npx vitest run` with:

- direct `import 'vscode'` resolving through the generated vitest alias;
- transitive resolution from `vscode-languageclient/node`, which calls a literal CommonJS `require("vscode")` that vitest aliases and server.deps settings do NOT rewrite (r3 HIGH-2): this is an OUTCOME requirement, mechanism deliberately unspecified until the spike proves one (likely a real resolvable test-only `vscode` package or another Node-resolution-level injection); the proven configuration is recorded in the config prompt only after the spike succeeds;
- proof the suite is not accidentally resolving a globally installed vscode module;
- the same config surviving a full gen + 0444 lock cycle;
- zero out-of-prompt config or fixtures needed by the built-in gate.

Spike evidence is recorded in the slice checkpoint; failure here stops the slice before behavioral prompts are authored. The generated mock is for generated-tree regression tests ONLY; it is never parity evidence (self-grading).

## The frozen oracle, runnable (r2 HIGH-1)

- Location: `apps/vscode/oracle/` (repo-owned, outside the generated tree, hand-written migration infrastructure, sanctioned as such).
- The survey commit freezes, before any generation: the behavior checklist, the public module paths and exports of every planned module (an interface manifest the prompts must satisfy), the oracle tests, and the oracle's OWN frozen vscode fake plus injected LanguageClient factory (independent of the generated mock).
- Runner: `apps/vscode/oracle/vitest.config.ts` resolves imports into `../.napl/src/typescript/`; command `npx vitest run --config apps/vscode/oracle/vitest.config.ts`. This is a SEPARATE mandatory gate from the in-gen vitest run.
- One-time reviewed import-path bridge is permitted before the first gen if a frozen path needs adjustment; after first gen the oracle is immutable (import flips only, the lsp-wave protocol).
- Disposition at parity: the oracle is deleted with the hand-written extension at tag vscode-ts-final; the tag preserves it for archaeology.

## Packaged smoke as a reproducible gate (r2 HIGH-3)

A generated integration runner (its own prompt, part of batch zero infrastructure) built on @vscode/test-electron:

- packages the VSIX from the generated tree;
- downloads a PINNED VS Code version;
- isolated --user-data-dir and --extensions-dir;
- two-process sequence (r3 MED-3): first resolve the downloaded executable's CLI (resolveCliArgsFromVSCodeExecutablePath) and `--install-extension` the VSIX into the isolated --extensions-dir; then launch that executable against the fixture workspace with the same isolated profile dirs and the test-entry mechanism, WITHOUT extensionDevelopmentPath, so the extension host loads only installed extensions;
- points napl.cliPath at the shipping binary;
- asserts activation, that the activated extension's URI resolves under the isolated extensions directory (proving the installed VSIX supplied the extension, not the source tree), a real hover response, and the never-writes-state invariant (full .napl/ manifest byte-compare before and after the session);
- writes logs, exits nonzero on failure.

This runs for EVERY batch. The maiden human-visible install (first batch) is an additional acceptance check, not the gate.

## Artifact inventory and ownership (r2 MED-4)

Generated (prompt-owned): package.json, all production .ts, tsconfig.json, vitest.config.ts, esbuild config, generated mock + generated-tree tests, language-configuration.json, syntaxes/napl.tmLanguage.json, .vscodeignore, extension README (lives in the generated root; all extension-facing documentation is prompt-generated, r2 LOW-9), integration-runner source. LICENSE: manifest license field generated; no LICENSE file this slice (deliberate omission, recorded).
Icon: SHIPPED WITHOUT an icon this slice. Binary assets have no byte-exact prompt path today; adding one is a separate toolchain feature if ever wanted. No hand-authored icon is silently retained.
Hand-written temporary: apps/vscode/oracle/ (deleted at parity).
Transient build artifacts: dist/, VSIX, lockfile-installed node_modules, test-electron downloads, profiles, logs (classified above).

## Migration method

1. Survey commit: derived from the ACTUAL post-lsp-wave tree, not memory (r2 MED-7). Freeze: commands including napl.revealLocation (URI parsing, selection, reveal), document selectors including .mapl and the alias extensions, activation events, grammar + language configuration, settings schema and defaults, startup/shutdown/restart/error behavior, every user-visible string, and the current VSIX file inventory. Plus the interface manifest (module paths/exports) and the oracle.
2. Batch zero (infrastructure) + spike.
3. Behavioral modules batch by batch: core modules (cliPath resolution with byte-pinned errors, options construction, status text, settings parsing) then the host-binding module (activation, client construction, status bar wiring). Standard gen gates plus the external oracle plus the packaged smoke per batch.
4. End state: hand-written extension and oracle deleted, tag vscode-ts-final, apps/vscode = prompts + state. Repo-level migration documentation lives outside apps/vscode.

## tests: frontmatter (honest debt note)

tests: still exists when this runs (removal is feature 3). New prompts carry minimal given/expect with behavior in prose, and migrate with the corpus during the removal's shadow phase.

## Conflict matrix (r2 MED-8)

- Independent: prompt authoring + gens in apps/vscode (own project state), the oracle directory.
- Serialized with named owner: root lockfile/dependency changes (batch zero owns its window), TypeScript-target toolchain fixes (toolchain lane owns; this lane files and waits), the site's VS Code docs page (site lane owns; this lane hands over content), shared docs (docs lane).
- The AST/docs lane may run concurrently ONLY on the independent set; any overlap item above serializes.

## Gates summary

Per gen: in-gen vitest (incl. generated-mock suite), attribution, deps, 0444. Per batch: external oracle green, esbuild bundle, vsce package, packaged smoke green (automated). Project: status clean, journal/map consistent. Repo: toolchain and site batteries untouched.

## Open decision for the maintainer (carried from rev 2)

vscode docs page timing: document the hand-written extension now and update after migration (serves users sooner), or document once after. Default if unstated: ship first, update after.

## Rev 2 review dispositions (codex, RETHINK)

HIGH oracle-not-runnable: external harness at apps/vscode/oracle with own config, frozen interface manifest before gen, one-time bridge, separate mandatory gate, deletion-at-parity disposition. HIGH mock unproven/self-grading: mandatory spike with the five proofs; mock demoted to regression-only; oracle carries independent fake. HIGH manual smoke: generated @vscode/test-electron runner, pinned version, isolated dirs, real VSIX install, hover + state-invariance assertions, every batch. MED inventory: full ownership table, no-icon decision, LICENSE field-only, transient artifacts classified. MED bootstrap: batch zero with pinned deps and lockfile, infra proofs before behavior. MED root mechanics: extension root fixed at the generated tree, exact cwds, status-clean build verification. MED acceptance surface: survey from the actual tree, revealLocation and full surface frozen. MED parallelism: conflict matrix replaces the blanket claim. LOW wording: extension docs generated in-root; repo docs outside.
