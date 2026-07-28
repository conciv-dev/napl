# Generation workflow

Date: 2026-07-28, revised same day for the query-pipeline slice (add/commit
staging, compile internalized, jq query surface, prompt builder, user-owned
manifests). Maintainer ruling stands: there is no harness product. The user
invokes the language from whatever agent session they already run; this
document is the workflow those sessions follow. Nothing in it adds
requirements to the language.

## The loop

1. `napl status <target>` — what needs doing: pending modules, attribution
   freshness with fix directives, manifest diagnostics.
   `napl status --module <m>` — the plan: owned globs, placement root,
   projection ownership, receipt requirements, wave position. Invariant
   facts only; validation happens at add.
2. Context: `napl q '<jq expr>' | napl prompt` — the exact specification
   prose, pinned cases, and standing laws for the files or sections the
   work touches. The canonical document (sections, cases, files, history,
   usage) is `napl q` with no arguments; pipe any command's JSON back
   through an expression with `-` (`napl status | napl q '.pending' -`).
3. Author the candidate tree in the session's own staging directory, never
   in a shared checkout. Candidates contain only the module's owned code
   paths — never manifests, never derived entry files.
4. Run the inferred gates against the candidate. Record each as a
   witnessed observation bound to the exact candidate tree hash.
5. `napl add <dir> --module <m> --attribution <map> [--usage <envelope>]`
   — stages: ingests, validates candidate against the slice, validates
   every attribution claim, attaches evidence. Failures surface here with
   commit's outcome classes. The staged record is transient litter under
   `.napl/staging/`, never committed to git.
6. `napl commit --staged <record>`. Handle the outcome: `stale-input` or
   `base-output-changed` — re-plan and re-author; `write-conflict` —
   surface to the operator; `lock-contended` — retry with backoff;
   terminal outcomes never retry unchanged.

Parallel width is safe by the language's parallelism invariant; how much to
use is the session's choice.

## Manifests are the user's

`Cargo.toml` at the workspace root and in every crate is a hand-editable
glue seam: edit it directly when generated code needs a dependency, and
let the build battery prove it. It is never part of a candidate, never
owned, never recorded. `napl status` diagnoses manifest/placement
mismatches as observations.

## Gate inference

The project's own tool configuration names the gates: Cargo.toml implies
cargo test and clippy; tsconfig.json implies tsc --noEmit even under Vite
(which does not typecheck); a vitest config implies vitest run. Explicit
user configuration overrides inference.

## Recommended defaults

Require green gates before add. Run the #41 score gates (clippy-max,
fallow) as the quality bar. Both are session policy: the language records
observations and never enforces them.

## Parallel sessions on one crate

The store supports concurrent module work, including modules sharing a
crate: semantic write sets are per module, shared entry files (crate-root
lib.rs, the command registry) are derived projections owned by nobody,
manifests belong to the user and are outside footprints entirely, and a
commit against a moved head with disjoint footprints rebases and installs.
Genuine overlap returns write-conflict rather than corrupting anything.

The convention that makes this safe in practice: each session builds its
candidate in its own staging directory, never in a shared checkout of the
crate. Wave order still applies: a module whose dependency's surface is
about to change should commit after it or expect stale-input.

## Co-located commits and the shared crate

Several modules share crate `crates/napl`. What each may touch: its own
code files (per its plan's owned globs). What nobody may touch: lib.rs and
the command registry (derived, recomputed at commit) and any Cargo.toml
(user seam). Sequential co-located commits need no coordination beyond
wave order; the store's decision table handles interleaving.
