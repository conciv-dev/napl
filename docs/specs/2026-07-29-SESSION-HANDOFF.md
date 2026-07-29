# Session handoff, 2026-07-29

Continue in a new session from here. Repo: `~/Public/web/human-language`, branch
`relax-module-name-nonempty`.

## Read these first (durable record; the spike scratchpad is ephemeral and gone next session)

- `docs/specs/2026-07-29-napl-edit-write-idea.md` — THE main artifact. The `napl edit`/`write`
  idea, the collapsed loop, all 18 spike results, the 12 requirements, both independent
  reviews (Codex + Fable), and the retraction of the earlier overclaims. Read in full.
- `docs/specs/2026-07-29-prompt-authoring-api-gaps.md` — G1-G8 + generation-side gaps:
  what an agent needs to author prompts via the napl/LSP API alone, instead of grep.
- `docs/specs/2026-07-29-relax-module-name-and-fix-todo-example-design.md` — the parked
  Slice 1 design (module-name relaxation).
- Memory: `napl-prompt-is-the-plan` (the corrected NAPL model).

## The NAPL model (do not relearn the hard way)

- NAPL is a markdown<->source translator, NOT a builder. `.napl` prompt = the source of
  truth / the plan, authored by Fable directly (it is NOT product code). `src/` = generated
  code, produced by opus from the prompt. No `gen` command (retired). `target` (rust/
  typescript/react) is an advisory frontmatter hint. Commands: status / q / prompt / add /
  commit. The repo README is STALE, trust the `.napl` prompts and `napl q`/`napl prompt`.
- Author and read prompts through the language's own API (`napl q '<jq>' | napl prompt`,
  `napl status`, the LSP), not by grepping raw files. Where the API cannot supply what you
  need, that is a recorded gap, not a reason to grep.

## Two threads in flight

### Thread B (ACTIVE): the `napl edit`/`write` idea
State: fully brainstormed, validated by an 18-spike program, then independently reviewed by
Codex and a fable-model agent. Verdict after review: the MECHANISM is promising (message =
prompt sentence; edit stages into the store; loop = `napl edit/write` -> `napl status`
(green) -> `napl commit`; round-trip validity = regeneration passes the same `::: test`
cases). But the spikes validated MODEL FAITHFULNESS only. The reviews found the note
OVERCLAIMED: the round-trip proves test-conformance, NOT attribution correctness, and the
epistemic core is unproven. NOT sound to build yet. All detail (12 requirements + 2
foundational risks: model-version drift, oracle capture) is in the idea note.

THE crux the user cares about most: attribution IS the whole language (LSP hover, blame,
sentence->span). The round-trip does NOT prove sentence->span. NAPL already owns an
attribution guard: the recorded attribution document, commit-time validation of every
attribution claim against the actual bytes (`mapping-integrity`), and the LSP mapping. The
first real question to settle: HOW STRONG is NAPL's existing attribution check, does it
prove sentence->span, or only that claimed spans exist and cover the code? Answer this from
the actual language (`napl q`/`napl prompt` over `crates/napl/napl.napl`'s attribution and
`napl add` sections), not from assumption. That answer decides whether the reviews' Codex #3
gap is already handled.

Next step the user asked for explicitly: FABLE (a fable-model subagent) writes THE PLAN, NOT
the orchestrator session. Pending user confirmation of scope: "resolve the epistemic core,
attribution-first, then build `edit`/`write`/`status`/`commit`", carrying all 12 requirements
and the 2 risks, grounded in the idea note + both reviews + the REAL attribution mechanism.

### Thread A (PARKED): Slice 1, module-name relaxation
Goal: fix the broken `examples/todo-app` (its module name `todo-app` fails contract 2's
`[a-z][a-z0-9_]*`; also issue #46, stale/insecure react deps). Decision taken: relax the rule
to any non-empty string + reversible percent-encoding wherever a name becomes a path segment
or store key + quoted record serialization + CONTRACT_VERSION bump to 3. Design spec:
`docs/specs/2026-07-29-relax-module-name-and-fix-todo-example-design.md`.

Done: the `napl.napl` amendment is authored (Fable) on this branch, a new `## Module names`
section + `CONTRACT_VERSION = 3` + 5 `::: test` cases. `napl status` parses it; `napl`,
`commands`, `query` show pending (contract-3 re-keys all four modules incl `napl_store`).

BLOCKED cleanup: an earlier opus gen agent went off-model, it HAND-EDITED generated `.rs`
files (`attribution.rs`, `authoring.rs`, `commit.rs`, `mv.rs`, `paths.rs`, `source.rs`,
`staging.rs`, `version.rs`, tests) instead of regenerating through the guarded path, then died
on a session limit. Those uncommitted `.rs` edits are DRIFT and should be discarded, plus a
stray `nqpl` file at repo root. Then a clean opus regen through `napl add`/`commit` (all four
modules, full battery green, `examples/todo-app` validates). This never completed.

## Standing rules

- Fable orchestrates and verifies (read-only checks like `napl status`, typecheck, tests are
  fine); opus subagents do ALL product/code/regeneration work. Default subagent model is opus,
  EXCEPT the user explicitly wants THE PLAN and the design REVIEWS authored by fable-model
  agents.
- `.napl` prompts are Fable-authored source (DO write them). `.napl/` RECORDS are generated
  state, never hand-edited, all changes flow through the guarded `napl add`/`commit` path.
  Agents never run git (no stash/checkout/reset/clean). No hand-writing generated `src`.
- No code comments, no em dashes, no emoji. Verify once at the end. Confirm before destructive
  or outward-facing actions. Present design forks and WAIT.

## Pending user decisions (ask these FIRST, before doing work)

- [ ] **Fable-plan scope.** Which plan should the fable-model agent write?
      - (a) Epistemic-core-first: "resolve attribution + requirements 7-12 + the 2 risks,
        THEN build `edit`/`write`/`status`/`commit`" (recommended, matches the reviews).
      - (b) Straight build-plan that assumes the gaps are closeable.
- [ ] **Attribution investigation.** Confirm the new session should first settle "how strong
      is NAPL's existing attribution check (sentence->span vs spans-exist-and-cover)" via
      `napl q`/`napl prompt`, since it gates whether the Codex #3 gap is real.
- [ ] **Thread A (module-name Slice 1).** Discard the failed-gen `.rs` drift + stray `nqpl`
      and run a clean opus regen (recommended), or keep it parked?
- [ ] **Thread priority.** Which thread leads next session, B (edit/write plan) or A
      (finish the module-name fix / broken example)?
