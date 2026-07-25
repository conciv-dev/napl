# napl init: a first-class first touch

Date: 2026-07-25. Status: rev 3 after two adversarial rounds (r1 napl-reviewer SOUND-WITH-FIXES, 9 findings applied; r2 codex gpt-5.6-sol, 14 findings, 1 CRITICAL, all applied; dispositions at the end). Maintainer directives (2026-07-25): TanStack-CLI-grade interactive UX for `napl init` (reference: https://github.com/tanstack/cli), and everything new is written in NAPL. Ships after the tutorial T1 lane, before release prep and the v0.0.1 tag.

## Current state (grep-verified)

`napl init` is a bare clap subcommand: no flags, no arguments, runs in cwd. It unconditionally creates the `.napl/` layout, a `lock.json` pinning `claude-sonnet-5` / `claude-cli` / agent preset `claude`, empty `map.json`, ts + react starter target trees with guard docs, `examples/greeting.napl`, a `.claude/settings.json` denying Edit on generated trees, and either installs the `napl status` pre-commit hook or prints the no-git notice. Every byte is pinned by init conformance scenarios (01, 02, 62, 63 family). napl-cli already depends directly on the generated `cmd_init_io` crate.

## Goals

1. On a TTY (stdin AND stdout both terminals), `napl init` becomes an interactive wizard: pickers, defaults, a plan summary, progress feedback, an epilogue.
2. Off TTY and under `--yes`, behavior stays byte-identical to today; zero golden edits to existing scenarios is a hard acceptance criterion, proven by preserving the legacy execution path itself, not a lookalike (see Legacy mode).
3. Every wizard answer has a flag equivalent with a pinned validation contract.
4. All new logic is generated from prompts. Hand-edits are confined to two one-line changes in main.rs. This is the language's new-feature-via-prompt-only validation.

## Non-goals

No telemetry. No npm `create-napl` wrapper this slice. No template marketplace. No wizard config files. No change to the sonnet model default (golden-pinned; changing it is a separate sanctioned-golden decision).

## Architecture (r2 CRITICAL fix: one facade at the existing dependency slot)

- `cmd_init_io` remains the ONLY init crate napl-cli names. Its prompt is amended so the generated crate exports: `InitArgs` (a `#[derive(clap::Args)]` struct: the flag schema), `run(root, args) -> i32` (the entry), and internally composes the subordinate generated crate `init_wizard_core` via `deps:` frontmatter. No new direct dependency for the binary; the crate graph is acyclic: napl-cli -> cmd_init_io -> init_wizard_core.
- `init_wizard_core` (new prompt, `src/cli/init_wizard_core.napl`, pure): the decision state machine, specified as a transition API pinned in its tests:
  `advance(facts, flags, answers) -> Ask(question) | Ready(plan) | Invalid(error)`
  One call per step; conditional follow-ups (custom agent command, subdirectory name) fall out of the transition function, so the shell never decides which question comes next (r2-4). Questions carry stable identifiers, choices, defaults, and validation; summary lines are plain semantic text, no ANSI (r1 MED-4).
- `InitFacts` (r2-5): an immutable snapshot the I/O side produces BEFORE the wizard starts: per-file existence for every candidate artifact, existing `.claude/settings.json` merge classification, hook state, ancestor `.git` discovery (not just cwd), destination existence and emptiness, per-target guard-file state. The summary renders predicted per-file outcomes (create, exists, update) from facts; the executor re-checks at write time and reports divergence honestly instead of contradicting the printed plan.
- Legacy mode (r2-6): a distinguished core outcome. Non-TTY with no flags, and `--yes` with no other flags, resolve to `LegacyPlan`, and the facade routes that outcome through the EXISTING `run(root)` code path unchanged: same ordering, wording, ancestor git discovery, settings merge, partial-write behavior, file modes, and no wizard text on any stream. Existing scenarios 01/02/62/63 pass without edits because they execute the same code.
- TTY interaction lives inside `cmd_init_io`'s generated shell code (prompts-only directive): inquire render-and-collect loop driven by `advance`, indicatif progress from the create-plan, uniform colorization of plain summary lines. inquire/indicatif/owo-colors are crates.io deps of the generated crate.
- clap version ownership (r2-2): clap is pinned once at the rust workspace level; the generated crate's prompt requires using that exact workspace version. The consuming binary gets a compile-and-parse test (help shape, flag round-trip) at the binary boundary, and the `Init(InitArgs)` tuple composition is verified against the intended `napl init --help` output, which becomes a NEW pinned conformance scenario (r2-13).
- Hand-edits, total: main.rs enum variant becomes `Init(cmd_init_io::InitArgs)`; the dispatch arm passes the args through. Two one-line edits at the existing seam, no manifest changes.

## UX specification (TTY path)

Wizard steps as core transitions; a flag-provided answer resolves its question without prompting:

1. Where: cwd when empty; when non-empty, "initialize here" vs "create a subdirectory <name>" (name prompt is a conditional follow-up transition).
2. Targets: multi-select from a new available-targets API; default typescript + react. `starter_targets()` is FROZEN as the legacy default set and order (r2-10); the wizard path validates selections, deduplicates, rejects empty.
3. Agent engine: claude (default) / codex / custom; choosing custom transitions to the command question.
4. Model: claude-sonnet-5 (default, unchanged) / claude-opus-4-8 / custom string, written to lock.json verbatim.
5. Git: with `.git` (ancestor-discovered), offer hook install, default yes. Without: default is exactly today's no-git notice; "git init + hook" is a TTY-only opt-in OUTSIDE the accepted-defaults set (r1 HIGH-1).
6. Example greeting: default yes.

Then: plan summary from facts, one confirm, per-file progress, epilogue (edit a prompt, `napl gen <target>`, `napl status`, docs link). ZERO filesystem mutation before the confirm (r2-12). Cancellation contract (r2-12): Ctrl-C or inquire cancel at any point exits 130, prints `init cancelled, nothing written` to stderr, stdout stays clean, no files touched. NO_COLOR: owo-colors via `if_supports_color`, inquire empty RenderConfig, NO_COLOR=1 run in the PTY gate.

## Flags contract (r2-7, r2-8, r2-9)

- `--yes` / `-y`: accept defaults for every UNRESOLVED question; with no other flags this is LegacyPlan.
- `--target <t>` repeatable (replaces the default pair; empty or duplicate values = validation error).
- `--agent <preset>` (claude|codex|custom).
- `--agent-command-arg <word>` repeatable (r2-9): maps 1:1 onto the lock schema's `Option<Vec<String>>`, no shell parsing ever; requires `--agent custom`; `--agent custom` without at least one command arg containing the placeholders = error. Resulting lock.json bytes pinned in a scenario.
- Git split (r2-8): `--hook` / `--no-hook` toggle hook install (requires a discovered repo for `--hook`); `--git-init` explicitly runs git init first (its subprocess failure = hard error with pinned stderr, exit 1).
- `--no-example`.
- Validation table (pinned as NEW conformance scenarios, exact stderr and exit codes): conflicting `--hook --no-hook` (clap conflicts_with, exit 2, clap's message shape as pinned), `--agent custom` missing command args (exit 1), `--agent-command-arg` without `--agent custom` (exit 1), empty/duplicate `--target` (exit 1), `--hook` with no repo and no `--git-init` (exit 1), placeholder validation failure (exit 1, consumes nothing).
- New-flag scenarios in addition: targets-only-rust, codex preset, no-example, `--yes` legacy equivalence, `napl init --help` exact output.

## Verification

- Existing init scenarios: unchanged bytes, guaranteed by the preserved legacy path.
- `init_wizard_core`: gated by its generated-crate unit tests AND a hand-written `src/equivalence/tests/init_wizard_core.rs` with its Cargo.toml dep line (r2-3). This is the standing equivalence pattern used by all 46 existing suites, sanctioned here explicitly: the corpus is hand-authored by design (it is the spec), the implementation is generated.
- Binary-boundary tests: clap compile/parse/help test in napl-cli (r2-2).
- PTY gate is MANDATORY, an acceptance criterion, not optional (r2-11): a PTY-driven test (portable-pty or equivalent; the dependency choice is open, the test is not) covering: full default flow, conditional custom-command flow, subdirectory flow, cancellation at each phase, invalid input retry, NO_COLOR=1, stdin-only and stdout-only half-TTY rejection (must take the non-interactive path), completion epilogue.
- Full battery as always. Conformance delta = ONLY the enumerated new scenarios; any existing-scenario diff is halt-and-investigate.

## Documentation carriers (r1 MED-5 + r2-13)

In-slice updates: `apps/site/content/docs/cli.mdx` (flag table + napl-help block), `quickstart.mdx`, `drift.mdx` (files init writes), `running.mdx` (hook description), `docs/src-map.md` (module inventory gains init_wizard_core, cmd_init_io description changes), `docs/architecture.md` (inventory: wizard ships as generated modules; hand-written remainder unchanged). Verified non-carriers: `install.sh` (points at `napl --help`), `rust/crates/napl-cli/Cargo.toml` (facade slot preserved, r2-1).

## Em-dash note (r2-14)

Frozen legacy output strings keep their existing bytes wherever goldens pin them; they are quoted, not authored. All NEW wizard copy, prompts, and scenarios are written without em dashes per AGENTS.md. The prompt files quoting legacy strings rely on the same lint reality as today's prompts (the napl/* lint rules govern authored code surfaces; goldens and state are excluded trees).

## Sequencing

spec approval -> new scenarios authored (sanctioned-new, including help and validation table) -> `init_wizard_core.napl` gen + hand-written equivalence suite -> `cmd_init_io.napl` amendment + regen (facade: InitArgs, advance-driven wizard, LegacyPlan routing) -> main.rs two-line seam edit -> PTY gate -> battery -> adversarial review -> commit. Slot: after tutorial T1, before release-prep v0.0.1.

## Open questions (user)

1. Directory mode: also add `napl init <dir>` positional that creates the directory? Recommendation: yes, one more scenario.
2. Cancellation exit code: 130 (SIGINT convention, specced above) or plain 1? Recommendation: 130.
3. `--json` introspection: defer to the AI-harness tooling slice (recommendation) or pull into v1?

## Review dispositions

r1 (napl-reviewer, SOUND-WITH-FIXES, 9 findings): all applied in rev 2; carried forward here (git default notice-only, sonnet frozen, question plan from core, plain summary lines, doc carriers, architecture.md inventory, NO_COLOR work, dual-TTY predicate, pedantic-clean).

r2 (codex, 14 findings): 1 CRITICAL crate-graph/seam-budget -> cmd_init_io becomes the single facade at its existing dependency slot, graph acyclic, zero manifest edits. 2 clap version ownership -> workspace pin + binary-boundary compile test + pinned help scenario. 3 frontmatter corpus is not an equivalence gate -> explicit hand-written equivalence suite sanctioned as the standing pattern. 4 conditional questions -> advance() transition API. 5 insufficient facts -> InitFacts snapshot + honest divergence reporting. 6 byte-identity boundary -> LegacyPlan routes through the preserved legacy code path, proven on 01/02/62/63. 7 --yes conflicts -> validation table with pinned stderr/exit codes. 8 --git ambiguity -> split --git-init vs --hook/--no-hook. 9 command string vs Vec<String> -> repeatable --agent-command-arg, no shell parsing. 10 scaffold vs adapters -> starter_targets() frozen, separate available-targets API. 11 optional PTY test -> mandatory acceptance criterion. 12 cancellation semantics -> no-mutation-before-confirm + exit 130 contract. 13 missing carriers -> drift.mdx, running.mdx, src-map.md added; Cargo.toml re-verified non-carrier under the facade; help output pinned. 14 em-dash contradiction -> frozen-legacy vs new-copy distinction stated.
