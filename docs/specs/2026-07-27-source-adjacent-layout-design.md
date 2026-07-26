# Source-adjacent generated code and structure-preserving output

Tracking issue: https://github.com/conciv-dev/napl/issues/41
Status: designed, sequenced after store activation + retirement + metadata fold.
Author: coordinator (Fable). Execution: gens + glue slices per the phase plan below.

## Maintainer order (2026-07-27, verbatim intent)

1. Generated source must be exposed outside the `.napl/` state directory, directly
   next to the prompt that generated it; symlinks may express one-to-many or
   many-to-many relationships where a single physical location must appear twice.
2. Generated output must preserve the directory structure of the `.napl` sources.
3. Do this right and do not hide anything ugly.
4. Prompt boilerplate describing filesystem placement ("Where this code lives") is
   a leaky abstraction and must go: placement belongs to the toolchain, not the
   authored source.

## Requirements

- R1 Every module's generated output is reachable at a stable, visible path
  adjacent to its authoring `.napl` file. No dot-prefix, no mirror copies.
- R2 The generated tree mirrors the authored tree at every depth:
  `src/store/store_hash.napl` -> `src/store/store_hash.rust/`.
- R3 Multi-target and any future many-to-many relationships are expressible.
  Symlinks are the sanctioned mechanism only where one physical location must
  appear in more than one place; no speculative symlink machinery before a
  concrete m:n construct exists in the language.
- R4 The store is untouched by this feature: history, blame, drift, and Move
  events stay content-addressed under `.napl/store/`. This feature moves LIVE
  outputs only.
- R5 No hidden mirrors. If a path appears twice, one is a symlink and `ls -l`
  says so.
- R6 Prompt purity: authored prompts carry intent, contracts, and declared deps.
  They do not describe crate directory names, workspace mechanics, or "touch
  nothing outside" boundaries. The gen harness injects placement and boundary
  instructions at gen time, derived from the layout model and the module's
  declared deps. A relayout must require zero edits to authored prompts.

## Decision: physical adjacency (design A)

Generated code physically lives next to its prompt:

```
src/
  Cargo.toml                  toolchain-generated workspace manifest (committed)
  store/
    store_hash.napl           authored source (the only human-written file)
    store_hash.rust/          generated crate: Cargo.toml, src/lib.rs [, src/tests.rs]
  cli/
    blame_render.napl
    blame_render.rust/
  .napl/
    store/                    content-addressed history (unchanged)
    lock.json                 engine/model config (unchanged)
```

Rejected alternative (symlink views over the current buried layout): keeps the
real files hidden in `.napl/src/` behind a facade of links, has Windows checkout
caveats, and fails R5's spirit. Recorded as fallback only if cargo cannot express
the mirrored workspace, which the layout below avoids by construction.

### Naming

`<module>.<target>/` (`store_hash.rust/`, later `store_hash.ts/`).

- Greppable, sorts adjacent to its `.napl` under mixed sort order, and makes
  multi-target adjacency trivial with no symlinks (two sibling dirs).
- Crate package names stay the bare module name (module names are globally
  unique; map.json v2 already keys by bare name), so inter-crate `use` paths and
  the deps gate are unaffected; only filesystem paths change.

### Workspace mechanics

- The cargo workspace root moves to `src/Cargo.toml`: toolchain-generated,
  committed, explicit members list (no glob magic), exactly like the current
  `.napl/src/rust/Cargo.toml` but with mirrored member paths
  (`"store/store_hash.rust"`, ...). The toolchain rewrites it on module
  add/remove/move; humans never edit it. Reviewable in diffs, honest in the tree.
- Inter-crate path deps are derived from the layout model: dependency `hash` from
  `cli/blame_render.rust` resolves to `../../core/hash.rust` via the module ->
  authored-dir mapping the toolchain owns. Gens do not guess paths; the injected
  preamble states each declared dep's resolved relative path (see R6 mechanics).
- Build junk: `src/target/` per cargo convention, gitignored. Build output is
  legitimately ignorable; source artifacts are not.

### Prompt purity mechanics (R6)

Today every authored prompt embeds a "Where this code lives" section naming its
crate dir, workspace expectations, and scope boundary. That is the layout model
transcribed by hand into every source file, i.e. the leak.

Change: the gen harness (cmd_gen_io's agent-task assembly) composes a placement
preamble at gen time from (module, target, layout rule, declared deps):

- where the crate lives and what files it may write (the scope gate, stated once
  by the machine that enforces it),
- the resolved relative path of every declared dep,
- the verification command to run from the workspace root.

The authored prompt keeps only the language-level contract: module intent, API,
corpus, declared deps in frontmatter. The "Where this code lives" sections are
deleted from all authored prompts in one retirement-style fold (expected no-op
gens: the injected preamble replaces the deleted prose verbatim at first, then
diverges only when the layout flips).

This ordering is deliberate: purity lands BEFORE the relayout, so the relayout
itself touches zero authored prompts and is proven to be a toolchain-only change.

### Store path model (R4 boundary)

Store trees and Move events record generated files by authored-relative path
(`store/store_hash.rust/src/lib.rs`, relative to `src/`). The live-tree
derivation in the status/gen path observes the same paths. History written before
the relayout keeps its old paths; continuity across the flip is carried by Move
events (below), which is exactly what they exist for.

### The relayout is a heal, not a migration

The store campaign already built the machinery this needs:

1. Flip the layout rule in the path-owning modules (paths_core + consumers).
2. Run the healing pass (`napl status --heal`). Under the new rule every
   generated crate is "a moved file set"; healing_io records proper Move events
   through `commit_event` and relocates each crate dir to its adjacent home.
3. Blame and `file_history` remain continuous across the flip because Move
   events preserve object identity; no history rewrite, no re-gen of any module,
   no hand-written relayout script.

This is the concrete payoff of R4: because history is content-addressed, moving
every live file is an ordinary recorded operation, not a migration project.

### Editor ergonomics (recommendation, not machinery)

`"explorer.sortOrder": "mixed"` in `.vscode/settings.json` makes each
`<module>.rust/` sort directly under its `<module>.napl`. Generated files remain
0444; directories stay writable (the gen process needs them). No file-nesting
tricks, no hiding.

### Symlinks (R3)

No current language construct produces m:n prompt/output relationships, so no
symlink machinery ships in this slice. R3 is held as a design constraint: the
layout model maps one module x one target to one directory, and any future m:n
construct must express the extra appearances as symlinks into the single
physical location, never as copies. First real construct designs its links then.

### ts target

Same rule, same slice mechanics, deferred to its own phase: no module in `src/`
declares a ts target today (map.json declaredTargets is rust-only). When ts gens
arrive, `<module>.ts/` lands adjacent under the identical layout model with no
new design work.

## Consumer change list (complete, from map/paths audit)

| Consumer | Change |
| --- | --- |
| paths_core | the layout rule itself: module+target -> adjacent dir |
| cmd_gen_io | write paths, scope gate, injected placement preamble (R6) |
| statusclass_io | observed generated-tree walk follows the layout model |
| healing_io | executes the relayout heal; afterwards simpler (authored and generated moves coincide) |
| driftdetect_io / driftdetect_replay | generated-path resolution |
| snapshot_io / snapshot_filter / snapshot_diff | walk roots |
| fsutil_io / paths_walk / discovery_core | walk + ignore rules for `*.rust/` dirs |
| map.json | retired into store head by the metadata-fold slice before this lands (prereq) |
| workspace manifest | moves to src/Cargo.toml, member paths mirrored |
| napl-cli glue | workspace-root constant, batch driver paths |
| napl-lsp | file resolution prompt<->generated both directions |
| VS Code extension | watcher globs, decoration of `*.rust/` as generated |
| CI | build/test cwd and --locked paths; conformance runner paths; equivalence suite paths |
| prek/lint | ignore `*.rust/` generated dirs where linters apply to source only |

## Phases

- P0 (prereqs, other campaigns): C4 store activation; retirement pass
  (prompts-at-gen/ + journal die); metadata fold (ir/ mapl/ attribution/
  map.json into store head).
- P1 Prompt purity: harness-injected placement preamble; delete "Where this code
  lives" from all authored prompts (fold-class, expected no-op gens).
- P2 Layout flip: paths_core + consumer gens (approx. 10-12 modules, spec-change
  class -> opus per tiering policy); workspace manifest generation; glue + CI.
- P3 The relayout heal: one healing pass records Move events and relocates every
  crate; verify continuity.
- P4 ts parity when a ts target exists in src/.

## Verification gates (per phase, machine-checkable)

- P1: every authored prompt greps clean of "Where this code lives"; gen of an
  unchanged module is a byte-identical no-op; conformance green.
- P2: cargo build/test green from src/ workspace root at the new paths;
  conformance + equivalence green; deps gate still fires on an undeclared
  sibling (negative test).
- P3: `napl status` fully clean after the heal (no moved/stale); `napl blame` on
  a relocated file shows continuous history across the Move event; zero files
  remain under `.napl/src/`; all generated files 0444 at their new paths.
- Rollback: P3 is a recorded heal, so reverting is a second heal under the old
  rule plus a workspace manifest regen; no history is lost either direction.
