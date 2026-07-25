# napl init: a first-class first touch

Date: 2026-07-25. Status: rev 2 after adversarial review round 1 (napl-reviewer substituting for codex, verdict SOUND-WITH-FIXES, all 9 findings applied; dispositions at the end). Maintainer directive (2026-07-25): `napl init` gets a TanStack-CLI-grade interactive UX (reference: https://github.com/tanstack/cli). Ships after the tutorial T1 lane, before release prep and the v0.0.1 tag, because init is the first thing an installed user runs.

## Current state (grep-verified)

`napl init` is a bare clap subcommand: no flags, no arguments, runs in cwd. It unconditionally creates the `.napl/` layout, a `lock.json` pinning `claude-sonnet-5` / `claude-cli` / agent preset `claude`, empty `map.json`, ts + react starter target trees with guard docs (AGENTS.md, CLAUDE.md), `examples/greeting.napl`, a `.claude/settings.json` denying Edit on generated trees, and either installs the `napl status` pre-commit hook or prints the no-git notice. Every byte of this is pinned by the init conformance scenarios (01-init-fresh and the git-variant scenarios). Output is a plain `create <path>` line list.

## Goals

1. On a TTY, `napl init` becomes an interactive wizard: pickers, sensible defaults, a plan summary, progress feedback, and a next-steps epilogue.
2. Off TTY (CI, pipes, the conformance runner) and under `--yes`, behavior stays byte-identical to today. Zero golden edits to existing scenarios is a hard acceptance criterion.
3. Every wizard answer has a flag equivalent, so the full matrix is scriptable non-interactively.
4. The wizard's decision logic is a generated NAPL module. This feature is the language's new-feature-via-prompt-only validation: prompts first, toolchain generates the implementation, only the TTY event loop is hand-written glue.

## Non-goals

No telemetry (nothing to disable; stays that way). No npm `create-napl` wrapper in this slice (separate follow-up once v0.0.1 is published). No template/add-on marketplace; targets are the built-in adapters. No color themes or config files for the wizard itself.

## UX specification (TTY path)

Flow, in order; a flag-provided answer skips its prompt (TanStack pattern):

1. Where: default current directory when it is empty; when cwd is non-empty, offer "initialize here" vs "create a subdirectory <name>". Open question 1 covers whether `napl init [dir]` also lands as a positional.
2. Targets: multi-select of the built-in target adapters (typescript, react, rust), default typescript + react (today's set, so the default plan equals current behavior).
3. Agent engine: select claude (default) / codex / custom command template; custom prompts for the `{task}`/`{dir}` template string, validated the same way lock.json validation does.
4. Model: select claude-sonnet-5 (default, UNCHANGED in this slice: the init goldens and README pin it, so changing the default is a separate sanctioned-golden decision, review HIGH-2) / claude-opus-4-8 / custom string. Free text allowed; written to lock.json verbatim.
5. Git: when `.git` exists, offer hook install, default yes (today's behavior). When no `.git` exists, the DEFAULT is today's behavior exactly: no git init, the pinned no-git notice; the wizard offers "also run git init and install the hook" as an opt-in extra that is NOT part of the accepted-defaults set, so `--yes` and non-TTY never take it (review HIGH-1: the 01-init-fresh golden pins the no-git notice byte-exact).
6. Example: include `examples/greeting.napl`, default yes.

Then: a colored plan summary block (every file to be created, the lock.json choices), one confirm prompt, per-file progress with a spinner while the coding-agent-independent scaffold writes (it is fast; the spinner is honesty about fs work, not decoration), and an epilogue: edit a prompt, `napl gen <target>`, `napl status`, docs link.

Interaction stack (hand-written glue, napl-cli deps): `inquire` for prompts, `indicatif` for progress, `owo-colors` for color. The wizard engages only when BOTH stdin and stdout are terminals (`std::io::IsTerminal` on both; review LOW-8). `NO_COLOR` support is explicit work, not a crate freebie (review MED-7): owo-colors styling goes through `if_supports_color`, inquire gets an empty `RenderConfig` when `NO_COLOR` is set, and the manual verification checklist includes a `NO_COLOR=1` TTY run.

## Non-TTY and flags contract

- Non-TTY invocation with no flags: exactly today's behavior, byte-for-byte, including every stdout line the scenarios pin. The conformance runner is non-TTY, so existing scenarios never meet the wizard.
- `--yes` (`-y`): accept all defaults, skip the wizard, TTY or not. With no other flags this is byte-identical to today's output.
- Flag equivalents, each usable non-interactively: `--target <t>` (repeatable, replaces the default pair), `--agent <preset>`, `--agent-command <template>` (implies custom), `--model <m>`, `--git`/`--no-git` (hook install toggle), `--no-example`.
- New flags are NEW behavior: each gets a sanctioned NEW conformance scenario (targets-only-rust, codex preset, no-example, yes-default equivalence). No existing golden changes; any diff in an existing scenario during this slice is a halt-and-investigate finding.

## Architecture: prompts first

- New pure module `init_wizard_core` (`src/cli/init_wizard_core.napl`, rust target): owns the decision state machine, INCLUDING the interactive flow itself (review MED-3): given the flags already provided and the environment facts (cwd empty or not, `.git` present or not), it emits the ordered list of questions still to ask, each with its choices and default; given the accumulated answers it emits the `InitPlan` (directory mode, target list, agent config, model, git actions, example inclusion), the plain-text summary lines, and the create-plan as data. Summary lines are PLAIN semantic text with no ANSI codes (review MED-4); the corpus pins plain lines and the glue applies color as a uniform presentation pass. Carries its given/expect corpus in frontmatter (until the tests-removal feature replaces that channel). No I/O, no TTY types in its API.
- `cmd_init_io` (already generated): its prompt is amended to consume an `InitPlan` instead of the fixed built-in plan, with the default plan defined to reproduce today's behavior exactly. This is a real behavioral prompt change with real patches expected; it is NOT under expected-no-op discipline, and it is gated by the unchanged existing init scenarios plus the new flag scenarios.
- Generated TTY shell `init_wizard_io` (`src/cli/init_wizard_io.napl`, rust target, `deps: init_wizard_core`): MAINTAINER DIRECTIVE 2026-07-25, everything from this point on is written in NAPL, so the render-and-collect loop is a generated I/O shell like every `cmd_*_io` module, not hand-written glue. It detects the terminal (both stdin and stdout), iterates the question plan the core emitted, renders each with inquire, feeds answers back, drives indicatif from the create-plan, colorizes the core's plain summary lines, prints the epilogue. Its prompt pins the decision-free contract: every branch it takes is dictated by core output. inquire/indicatif/owo-colors are crates.io dependencies of the generated crate (the deps gate polices sibling path-deps only). Generated code stays clippy-pedantic-clean and comment-free (review LOW-9).
- Flag schema is generated too: `init_wizard_core` (or a dedicated `init_args` module if attribution favors the split) exports a `#[derive(clap::Args)]` `InitArgs` struct, so the flag names, defaults, and help text are prompt-authored. Hand-edits collapse to two one-line seam touches in main.rs: the enum variant becomes `Init(InitArgs)` and the dispatch arm calls the generated shell. main.rs itself stays the hand-written bootstrap kernel deliberately: it is the binary that runs gen (a broken regen of it would have to be repaired outside the toolchain), and the clap enum is the most widely-coupled type in the binary, exactly the shape-change regen risk the fixpoint run documented. No new hand-written file, no new logic outside prompts.
- `docs/architecture.md` inventory update in the same slice (review MED-6): the wizard ships as two generated modules; the hand-written remainder is unchanged (clap schema + dispatch only).

## Documentation carriers (review MED-5)

`apps/site/content/docs/cli.mdx` (the napl-help block and the flag table it will need) and `quickstart.mdx` document init's observable text and go stale the moment flags land; both update in-slice. The napl-help block is a highlight grammar, not binary-verified, so this is accuracy drift rather than a golden, but the slice treats it as a carrier. `install.sh` is a verified non-carrier (it points at `napl --help`, not init output).

## Verification

- Existing init scenarios: unchanged, green, zero deltas (the acceptance criterion of goal 2).
- New scenarios for each flag path, sanctioned as new goldens in this slice.
- `init_wizard_core`: its frontmatter corpus plus `src/equivalence` replay, standard gen gates (attribution, lock, status clean).
- TTY loop: not corpus-testable (verified: the conformance runner spawns with stdin ignored, so IsTerminal is false in every environment including CI). `init_wizard_io` is gated by its in-gen cargo test plus a manual verification checklist (wizard run, NO_COLOR=1 run, non-TTY equivalence spot-check) and a PTY-driven smoke test if `portable-pty` proves low-friction (open question 2); the decision surface lives in `init_wizard_core`'s corpus either way.
- Full battery as always: conformance, workspace tests, clippy, equivalence, generated-tree tests, status clean.

## Sequencing

spec review -> user go -> new scenarios authored (sanctioned-new) -> `init_wizard_core.napl` authored + gen -> `cmd_init_io.napl` amendment + regen -> clap + TTY glue -> battery -> adversarial review -> commit. Slot: after tutorial T1 lane, before release-prep v0.0.1.

## Open questions (user)

1. Directory mode: keep cwd-only (with the non-empty-dir guard prompt), or also add `napl init <dir>` positional that creates the directory? TanStack creates; classic `git init` semantics stay in cwd. Recommendation: add the positional, it is one more flag scenario.
2. Is a PTY smoke test worth the dependency, or is manual-checklist verification of the TTY loop acceptable for v1?
3. `--json` introspection (machine-readable list of available targets/presets, TanStack's agent-friendly pattern): v1 or defer to the AI-harness tooling slice (docs/specs/2026-07-24-ai-harness-tooling-design.md), which already owns the JSON CLI contract? Recommendation: defer to that slice so the contract is designed once.

(Resolved in rev 2: the model default stays claude-sonnet-5 in this slice; changing it is a separate sanctioned-golden decision. Review HIGH-2.)

## Review round 1 dispositions (napl-reviewer substituting for codex; verdict SOUND-WITH-FIXES)

1. HIGH-1 interactive git default vs pinned no-git notice: fixed, notice-only default, git-init is a TTY-only opt-in outside accepted defaults.
2. HIGH-2 model default is golden-breaking: fixed, sonnet frozen for this slice, question retired.
3. MED-3 flow logic smuggled into glue: fixed, core emits the ordered question plan; the shell is render-and-collect.
4. MED-4 ANSI in corpus vs presentation in glue: fixed, core emits plain semantic lines, color is a uniform presentation pass.
5. MED-5 missing doc carriers: fixed, cli.mdx and quickstart.mdx added as in-slice carriers, install.sh recorded as verified non-carrier.
6. MED-6 architecture.md inventory: fixed, inventory updates in-slice; superseded in part by the prompts-only directive, the wizard ships as generated modules.
7. MED-7 NO_COLOR accuracy: fixed, concrete if_supports_color + RenderConfig work plus a NO_COLOR=1 manual check.
8. LOW-8 TTY stream: fixed, stdin AND stdout must both be terminals.
9. LOW-9 pedantic clippy and size: acknowledged, generated code held to pedantic-clean, comment-free.

Post-review maintainer directive folded in: everything from this point on is written in NAPL. The TTY loop became the generated `init_wizard_io` shell, and the flag schema became a generated `#[derive(clap::Args)]` struct; hand-edits are two one-line seam touches in main.rs.
