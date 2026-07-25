# selfhost === src: retiring the campaign vocabulary

Date: 2026-07-25. Status: rev 2 after adversarial review round 1 (gpt-5.6-sol: approve with fixes; all applied). Maintainer directive (2026-07-25): once the campaign completes, the self-host concept disappears; the prompts are simply the source. Executes immediately after rust-final, before AST/docs.

## What changes

1. Directory: selfhost/ becomes src/ at the repo root (verified: no existing root src/, pnpm-workspace globs are apps/*, npm/*, packages/*, conformance, so src/ cannot accidentally become a package). The prompts keep their layout; .napl/ moves with its project root.
2. Vocabulary purge in human-facing surfaces going FORWARD: "selfhost", "self-host", "stage0/1/2", "campaign" leave the live docs, site copy, CLI help, README, AGENTS.md. Historical documents are PRESERVED: committed specs under docs/specs/ and git history are the record and are not rewritten; only living documentation changes.
3. docs/selfhost-map.md becomes docs/src-map.md (module reference); docs/selfhost.md compresses into docs/architecture.md (how the toolchain builds from prompts, permanent-glue inventory, fixpoint definition; one sentence on self-building, no saga).
4. Site: /selfhost route becomes /source: route file, routeTree.gen regeneration, nav and sidebar labels, selfhost.it.test.ts renamed and retargeted, content/docs/selfhost.mdx renamed with meta.json update, copy reframed from "watch it host itself" to "browse the toolchain's source". Pre-launch, no redirect infra; if deploy happened by then, add a wrangler redirect in the same slice.
5. A short root README paragraph states what src/ is (the compiler's prompt source, not a conventional app source dir) to preempt the monorepo-convention misread.

## Path carriers (explicit inventory; grep-verified at review time, re-grep at execution)

Build-level (the heavy ones, NOT "one mechanical retarget"):
- rust/crates/napl-core/Cargo.toml: dozens of generated path-deps into ../../selfhost/.napl/src/rust/*.
- rust/crates/napl-cli/Cargo.toml: same pattern, dozens more.
- selfhost/equivalence/Cargo.toml: path-deps from line 7 on; the whole equivalence workspace moves inside the renamed root.
- Cargo lockfiles referencing those relative paths regenerate in-slice.

Config and tooling:
- .pre-commit-config.yaml exclusion (line ~10): DECISION: replace the selfhost/ exclusion with two precise ones: src/.napl/ (generated tree) and src/equivalence/target/; the prompts themselves and equivalence Rust sources become hook-covered on purpose, since "src is just source" implies normal tooling coverage; verify hooks stay green on the moved tree.
- .fallowrc.json (line ~12) ignore patterns: same precision rule.
- AGENTS.md operational paths (line ~9 and throughout).
- .claude/agents/*.md napl agent definitions (they cite selfhost/ paths and the state-hazard rule).

Tests and fixtures:
- packages/napl-grammar/tests/grammar.test.ts (~line 11), packages/napl-editor/tests/editor.test.tsx (~15), packages/napl-wasm/tests/wasm.test.ts (~23, ~71 incl. state paths).
- apps/site/scripts/build-fixtures.ts (~31) fixture source root.
- apps/site fixture taxonomy: src/lib/fixtures.ts collection type carries the literal 'selfhost', test/fixtures.test.ts asserts it, and every src/fixtures/modules/*.json record embeds "collection": "selfhost". The collection value renames to 'source'; the JSON is REGENERATED via the fixture builder after the type and builder change (never mechanically rewritten), and the fixtures test updates with the type.
- apps/site e2e selfhost.it.test.ts (renames with the route).

Docs and content: all selfhost links in content/, README, DESIGN, plus the two reframed docs.

Verified non-carriers (checked, listed so nobody re-litigates): pnpm-workspace.yaml (no selfhost glob, no src glob); conformance/ (zero selfhost matches; corpus paths are fixture-local .napl/src/... which do not move).

## Conformance goldens: expected delta is ZERO

The corpus contains no repository-path references. Sanctioned golden changes in this slice: none expected; ANY conformance diff during the rename is an unexpected finding to investigate and halt on, not to sanction.

## State-integrity gate (explicit, not assumed from the reorg precedent)

Before and after the directory move, prior to any other edit:
1. Byte-compare the moved .napl/ tree (map.json, journal.jsonl, attribution/, ml or mapl layer, ir/, prompts-at-gen/, src/) manifest-style: paths, hashes, permissions.
2. grep the entire state tree for absolute repository paths (must be none) and for the literal selfhost (must be none post-move).
3. napl status from the new root: all-clean, no healing entries triggered by the move.
4. Generated crates still 0444.
Only then do the config/test/docs retargets proceed.

## Prompt-body purge step (explicit, after the state gate, before retargets close)

At least one prompt body carries the vocabulary (cli/cmd_gen_io.napl contains "self-host", mirrored in its prompts-at-gen snapshot); a re-grep at execution finds any others. These are PROMPT EDITS, not file moves, and follow the standing discipline: after the byte-identical state gate passes, edit each carrying prompt to drop the term (wording-only), regenerate that module as an expected-no-op (zero source patches; journal, map, mapl, and prompts-at-gen updates are the honest expected metadata), verify napl status clean. Only these modules regen; the slice ends with zero "selfhost"/"self-host" matches in prompts AND state snapshots, achieved through the toolchain, never by editing state files.

## Sequencing and staffing

One slice, after rust-final. napl-mechanical executes the enumerated carrier sweep (fully specified above); napl-site-ui owns the /source route and copy reframe with screenshot verification; orchestrator authors the replacement copy blocks and the README paragraph in the briefs, and runs the state-integrity gate personally. Full battery: conformance (zero-delta rule), workspace tests, wasm/editor/grammar package tests, site e2e, lint:content, hooks on a real commit, screenshots. Adversarial review before commit.

## Non-goals

No prompt-body rewording beyond the term purge (behavioral prompt edits follow expected-no-op discipline separately). No rewriting of historical specs. No redirect infrastructure pre-deploy.

## Review round 1 dispositions

1. Rust path-deps not acknowledged (HIGH): fixed, build-level carriers section leads the inventory.
2. Missing carriers (HIGH): fixed, explicit inventory including pre-commit, fallowrc, three package test suites, fixture builder, route tree, mdx and meta.json, AGENTS.md, .claude agents, plus the preserved-history decision for old specs.
3. State identity assumed (MEDIUM): fixed, explicit four-step gate run by the orchestrator.
4. "Few goldens" inaccurate (MEDIUM): fixed, expected delta zero with halt-on-any-diff rule.
5. Root src/ tooling semantics (MEDIUM): fixed, precise exclusion decisions, README paragraph, verified non-carriers recorded.
