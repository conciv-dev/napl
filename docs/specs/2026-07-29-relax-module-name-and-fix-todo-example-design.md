# Relax module-name validation and repair the todo example

Date: 2026-07-29

## Problem

The `examples/todo-app` example does not work. `napl status` in that workspace fails
before anything else:

```
module name "todo-app" is not [a-z][a-z0-9_]*  ->  outcome: mapping-integrity, retryable: false
```

Under contract 2 the generated parser rejects the hyphen in `todo-app`. Every command
against the example short-circuits at this check, so the example is dead: its `react`
target, its attribution, and its dependency state are all unreachable behind the name
error.

Two facts frame the fix:

- The `[a-z][a-z0-9_]*` constraint is **not** authored anywhere — neither in
  `crates/napl/napl.napl` nor in the governing spec it defers to
  (`docs/specs/2026-07-27-deterministic-compiler-plan.md` rev 4). The frontmatter-parsing
  prose (`napl.napl:9-106`, the `napl-core` parse bullet) lists the `module` key but states
  no rule for its value. The generator invented the regex to fill that gap and emitted it
  into generated code (`crates/napl/src/source.rs:86`, locked). So this is not loosening an
  existing law; it is **authoring** the rule the language was missing.
  The edit site was located the language-native way: `napl q '.modules[] |
  select(.name=="napl") | .sections[]' | napl prompt` returns the exact parsing prose to
  amend.
- A `target` in NAPL is an advisory frontmatter hint, not a compiler concern. `react` is
  already a legal value (`examples/todo-app/todo-app.napl` declares `targets: [react]`).
  There is no first-class "React target" to build. Earlier exploration that treated React
  as a target-definition with its own surface grammar was a wrong turn and is out of scope.

## Decision

Relax module-name validation to **any non-empty string**. Do not rename the example.
The predicate is exactly:

```
name != ""
```

Nothing else: single-line, whitespace, punctuation, hyphens, dots, and unicode are all
legal. This was the maintainer's explicit call.

### Accepted implication

Module names are not joined against the workspace root to fabricate prompt paths — prompts
are located by workspace discovery, so prompt resolution is unaffected (`napl.napl:496`).
However, a module name **is** used as a record filename and store key:

- `.napl/attribution/<module>.yaml`
- `.napl/ir/<module>.yaml`
- `.napl/mapl/<module>.mapl`
- the store root map is keyed by module name

`todo-app` is filesystem-safe (a hyphen is a normal filename character), so the example
works under the relaxed rule. A genuinely path-hostile name (one containing `/` or `\`, or
`.`/`..`) would be accepted by the parser and could collide with or escape the record
layout. The maintainer accepts this: the language rule is non-empty-only; authoring a
path-hostile module name is the author's problem, not the parser's. No path-safety floor is
added.

## Approach

Prompt-first, through the language. No generated `.napl/` state is hand-edited, and no
generated Rust is hand-written.

### Slice 1 — relax the rule (language change)

1. Author the rule explicitly in `crates/napl/napl.napl`'s frontmatter-parsing spec: the
   `module` frontmatter value is any non-empty single-line scalar; an empty value is the
   only rejection, surfaced as the existing name error class. State it as prose plus a
   pinned conformance case so the generator stops inventing a tighter regex.
2. Add conformance cases: `todo-app` (and at least one other non-identifier name) is
   accepted; the empty string is rejected. These land as body `::: test` directives on the
   owning module, byte-identical goldens regenerated only as sanctioned by this change.
3. Regenerate the `napl` module through the guarded workflow (`napl add` / `napl commit`)
   so `crates/napl/src/source.rs` is reproduced without the `[a-z][a-z0-9_]*` check. The
   generated tree is authored by an opus subagent against its final location; the file is
   never hand-edited.
4. Gate: the full conformance corpus is green, `cargo test` passes for both crates and
   `napl-store`, and `napl status` in `examples/todo-app` no longer reports the name error.

### Slice 2 — refresh the todo example dependencies (issue #46)

Once the example validates, resolve the five open Dependabot alerts on
`examples/todo-app/.napl/src/react/package-lock.json`:

- Vitest before 3.2.6 (critical, alert #8)
- Vite before 6.4.3 (high #9, medium #10), Vite before 6.4.2 (medium #7)
- esbuild before 0.25.0 (medium #6)

The react target's `package.json` and `package-lock.json` sit under
`examples/todo-app/.napl/src/react/` — **generated state**, not a user seam. (The
generation-workflow spec's "manifests are the user's" rule is about the rust `Cargo.toml`;
it does not cover a generated JS tree.) Issue #46 is explicit: the lockfile must not be
hand-edited; the fix flows through generation inputs plus `napl add` / `napl commit`.

1. Change the generation input that selects dependency versions so the react target pins
   patched majors (Vitest 3.2.6+, Vite 6.4.3+, esbuild 0.25.0+; align
   `@vitejs/plugin-react` and any peers). Regenerate the react target and install through
   the guarded workflow so `.napl/src/react/` is reproduced; never hand-edit it.
2. Re-run the inferred gates (tsc --noEmit, vitest run) against the regenerated candidate;
   record them as witnessed observations bound to the candidate tree hash.
3. Gate: alerts #6–#10 resolved, the example builds and tests green from generated output,
   conformance and repository verification batteries remain green.

**Open question (resolve during planning, via `napl status --module` / `napl q`):** where
exactly a JS dependency version is specified as a generation input. The behavioral prompt
(`todo-app.napl`) describes the app, not its toolchain versions, so the pin lives elsewhere
(a generation config, a placement/manifest input, or the regenerating agent's instruction).
This must be pinned down before Slice 2 is planned; if it turns out the example needs no
dependency-version source of truth at all, Slice 2 folds into issue #46 as a separate plan.

## Non-goals

- No first-class React target-definition (surface grammar, placement, build gates). Target
  stays an advisory hint.
- No module rename, no `napl move`/rename path.
- No path-safety floor on module names beyond non-empty.
- No hand-written Rust and no hand-edited `.napl/` records anywhere.

## Orchestration

Fable orchestrates; all implementation (napl.napl prose + conformance cases, regeneration,
dependency source edits) is delegated to opus subagents through the guarded add/commit
path. Agents never run git. The verify battery runs once at the end of each slice. Merges
and pushes need the maintainer's explicit OK. Work lands on a feature branch, never `main`.
