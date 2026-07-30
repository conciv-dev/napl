# Markdown modules and advisory target hints

Date: 2026-07-29. Status: approved in collaborative design review. This design
defines the next contract revision and covers issues #44 and #46, the related
LSP isolation behavior from #36, and the committed prompt-path prerequisite
tracked by #47.

## Purpose

NAPL connects authored specification prose to source and source back to its
governing specification. It is not a framework registry, package manager, build
system, or test runner.

The current contract gives `target` too much authority. A target name selects a
built-in definition, partitions the dependency graph, controls ownership and
parsing, and enters committed identity. This rejects the existing React example
even though `react` should only provide useful generation context.

The current discovery path also gives one malformed prompt too much authority.
One parse failure prevents every workspace command from exposing otherwise
valid modules.

This revision makes module mechanics target-independent, treats target entries
as composable hints, adopts ordinary Markdown as the canonical authored format,
and isolates prompt parse failures by path and dependency closure.

## Principles

1. NAPL owns relationships between prose, cases, source ranges, dependency
   surfaces, and committed snapshots.
2. Frameworks and languages do not require registration before their source can
   be committed.
3. Hints may improve context and suggest external gates, but may never grant or
   deny permission to create source.
4. A malformed prompt affects its own module and dependent work, not unrelated
   modules.
5. Authored modules are Markdown documents. MDX is not part of the language.
6. Persisted state and existing `.napl` documents require an explicit,
   deterministic migration. Generated state is never repaired by hand.

## Authored documents

### Canonical extension

`.md` is the canonical extension for authored NAPL modules. Every authored
module in this repository migrates from `*.napl` to `*.md` in this revision.

The implementation continues reading `.napl` documents so persisted projects
can migrate. New modules and all repository-owned modules use `.md`.

MDX is not discovered. NAPL directive values contain inert data such as flow
mappings with braces. MDX would assign JavaScript and JSX meaning to otherwise
valid specification text and introduce an execution-oriented parser that NAPL
does not need.

### Markdown discovery

A `.napl` file is always a candidate module for compatibility. A `.md` file is a
NAPL module exactly when its opening YAML frontmatter contains a top-level
`module` key.

Discovery performs a lightweight frontmatter scan before invoking the complete
NAPL parser:

- no opening frontmatter or no top-level `module` key means ordinary Markdown;
  NAPL ignores the file
- a top-level `module` key means the file receives complete NAPL parsing and
  diagnostics
- malformed NAPL Markdown is retained as a path-scoped diagnostic
- duplicate module identities are diagnostics on every conflicting document;
  the ambiguous module is unavailable, while unrelated modules remain visible

### Module identity

The value of `module` may be any nonempty YAML string. NAPL does not impose a
case, slug, identifier, or package-name convention.

Module identities are exact decoded strings. They are never interpolated into
filesystem paths, staging directory names, generated identifiers, or shell
commands. Filesystem records use content hashes or an unambiguous encoded key.
Dependencies and CLI arguments carry the exact string value.

The prompt path determines source placement. The module name does not.

## Advisory hints

The existing `targets` frontmatter field becomes optional and defaults to an
empty list. Its values are advisory capability hints rather than target
definitions.

- Any string is accepted.
- Unknown hints are preserved and never cause an error.
- Known hints contribute curated generation context and suggested external
  gates.
- Multiple hints compose by set union. Context and gate suggestions are
  deterministically ordered and deduplicated.
- Hints never control graph membership, ownership, placement, parsing,
  candidate acceptance, mechanical target identity, or whether a command may
  operate.

For example, `[react, solid]` contributes both known context profiles and the
union of their suggested gates. It is not a contradictory target selection.

Gate suggestions are observations for the calling session. NAPL does not run or
enforce them. Exact commands come from user-owned project configuration such as
package scripts, not hardcoded framework commands.

The canonical module document exposes the authored values as `hints`. A module
plan exposes `suggestedGates` as sorted capability names such as `typecheck`,
`test`, and `build`. `napl prompt` appends the deterministic guidance for known
hints to selected module context. Unknown hints appear in `hints` and contribute
no built-in guidance or gate capabilities.

## Target-independent mechanics

### Source ownership

Every module may own files under `<prompt-directory>/src/**`. Manifests, lock
files, build configuration, HTML entry documents, and other project glue remain
user-owned. A candidate may not install those seams through NAPL.

Unknown file extensions under `src/**` are accepted as opaque committed output.
Opaque files participate in tree identity, attribution, history, and reverse
lookup but contribute no parsed public surface.

### Language inference and surfaces

Known source behavior is selected per file extension, not per module hint:

- `.rs` uses Rust parsing and Rust public-surface extraction
- `.ts` uses TypeScript parsing and TypeScript public-surface extraction
- `.tsx` uses TypeScript with JSX parsing and the same explicit-export surface
  rules
- other extensions remain opaque until parser support exists

A module may contain several known and opaque file types. Surface entries carry
their language and path so dependency consumers receive an unambiguous combined
surface.

Rust crate-root projection is triggered by committed Rust source where the
projection applies, not by a `rust` hint. No projection is inferred for opaque
languages.

### Dependency graph

Compilation builds one graph from all valid modules. `deps` refers to exact
module identities. Hints do not partition the graph.

A dependency contributes its committed combined surface. A private source edit
that leaves the surface unchanged does not invalidate dependents. A public
surface change does.

## Commands and persisted state

The target positional argument leaves the core workflow:

```text
napl status [--module <module>]
napl q [<expression>] [input]
napl prompt
napl add <candidate> --module <module> --attribution <map> [--usage <file>]
napl commit --staged <record>
```

Internal compilation also operates by module without a target selector.

`ModuleState`, receipts, slices, events, and snapshot indexes stop carrying a
target identity. Module state is keyed by exact module identity. The closure
manifest and `inputKey` contain:

- contract version
- normalized authored document hash
- direct dependency surface hashes
- prompt-relative placement facts
- source ownership policy version
- surface extraction policy versions used by known files

They do not contain advisory hints separately because the normalized authored
document already commits their bytes. Changing hints changes authored input but
does not reinterpret ownership or existing source.

Committed `ModuleState` stores the workspace-relative prompt path and committed
prompt blob. The path supports snapshot-resolved `q` and `prompt` references but
does not enter generation identity. Moving a prompt updates location metadata
without pretending its specification or generated semantics changed.

This is a contract-version migration. Old content-addressed objects remain
readable history. Current modules become pending and recommit under the new
target-independent state shape. Old receipts cannot be submitted under the new
contract.

## Bidirectional relationship

NAPL maintains these links:

- prompt sections and directive cases to source file ranges
- source file ranges to their governing prompt sections and cases
- modules to direct dependency surfaces
- query references to committed prompt and source blobs at one snapshot
- history to the exact authored input, source tree, attribution, and observed
  evidence used by a commit

`napl q` exposes these relationships in the canonical document. `napl prompt`
materializes selected committed references. `napl add` validates a candidate and
its attribution. `napl commit` preserves the validated relationship.

Framework setup, dependency installation, builds, typechecks, tests, and
deployment remain outside this boundary.

## Isolated discovery

Discovery returns a report with valid modules and path-scoped diagnostics rather
than returning either every module or one error.

Each diagnostic contains at least the workspace-relative path, stable outcome,
detail, and source location when available. Results are deterministically sorted
by path.

The canonical document and status report use this shape:

```json
{
  "diagnostics": [
    {
      "detail": "<stable detail>",
      "lines": [1, 1],
      "outcome": "mapping-integrity",
      "path": "path/to/module.md"
    }
  ],
  "modules": []
}
```

`lines` is `null` when no precise range is available.

### Observational commands

`status` and the canonical `q` document expose valid modules and discovery
diagnostics together. They never silently omit an invalid candidate module and
never fabricate a module identity from malformed input.

Workspace status exits nonzero when discovery diagnostics exist, while still
printing the complete partial report. Identity `napl q` succeeds when it can
build the canonical partial document, allowing callers to inspect and select its
diagnostics. A query-expression failure keeps its existing nonzero behavior.

An invalid module has no canonical module entry when its identity cannot be
parsed. Its path remains visible in the top-level diagnostics collection.

### Module-scoped operations

An operation on a valid module proceeds when that module and its complete
dependency closure are valid, even if unrelated prompts are malformed.

The operation fails when:

- the requested module is invalid or ambiguous
- a declared dependency is missing, invalid, or ambiguous
- incomplete discovery makes the requested dependency closure unknowable

The error names the blocking module identity when known and every relevant
diagnostic path. Unrelated diagnostics do not block `add`, context queries,
status planning, or other module-scoped work.

Workspace-global operations fail only when completeness is required for a
truthful result. Their errors identify the invalid paths that prevent the
decision.

Fixing a prompt removes its diagnostic on the next discovery and restores its
normal module view without a side-channel repair record.

## Markdown LSP

The LSP accepts both Markdown and legacy `.napl` documents. For Markdown, it
activates NAPL behavior only when the opening frontmatter contains a top-level
`module` key.

Ordinary Markdown receives no NAPL diagnostics, navigation, hover, completion,
or workspace effects.

Markdown modules receive feature parity with current NAPL documents:

- syntax and directive diagnostics
- module and dependency diagnostics
- prompt and generated-source locations
- hover and context information
- workspace discovery and change tracking
- snapshot-aware navigation where committed state is required

The client may register for Markdown broadly, but the server must classify the
document before producing NAPL behavior. One malformed Markdown module produces
diagnostics for that document while valid open documents continue working. This
applies the same isolation model to issue #36.

Prompt moves and `.napl` to `.md` renames use the sanctioned move and commit
workflow. Committed prompt-path metadata updates with the move.

## React and todo example migration

React needs no built-in target definition. The `react` hint supplies curated
context and suggested gates. `.tsx` support supplies the only React-specific
source mechanic needed by the compiler.

The todo example migrates as follows:

1. Its authored document becomes Markdown and keeps the exact module identity
   `todo-app`.
2. Its hint list contains `react`.
3. Existing React source seeds a candidate rooted at
   `examples/todo-app/src/**`.
4. The candidate is validated and installed through `napl add` and
   `napl commit` with fresh attribution.
5. `package.json`, its lockfile, Vite configuration, TypeScript configuration,
   and HTML remain user-owned at `examples/todo-app/`.
6. Those user-owned dependencies are upgraded in risk-separated batches until
   the open Vitest, Vite, and esbuild alerts tracked by #46 are resolved.
7. The legacy `.napl/src/react` output is retired only by
   `napl init --migrate --apply` after the new source commit is proven. No agent
   or maintainer edits generated state by hand.

`napl init --migrate` is a read-only migration plan. Adding `--apply` performs
the planned contract and legacy-layout migration. The operation is idempotent.
It refuses to retire legacy output until the replacement committed tree and
user-owned seams are present. Re-running it after success reports no work.

## Delivery order

1. Introduce the new contract shapes, advisory hints, generic ownership, and
   extension-based parsing.
2. Add Markdown discovery and migrate every repository-owned authored module to
   `.md` through sanctioned moves.
3. Update the LSP and editor client for classified Markdown behavior.
4. Migrate the React todo example and resolve #46.
5. Implement isolated discovery across CLI, query, and LSP surfaces to resolve
   #44 and the overlapping behavior in #36.
6. Recommit all modules, verify the complete battery, and confirm clean status.

React delivery precedes parse-isolation delivery as ruled by the maintainer.

## Verification

The conformance corpus remains the sole CLI specification. Golden changes for
this contract revision are deliberate and reviewed as part of the migration,
never incidental.

The implementation pins at least these behaviors:

- omitted `targets` defaults to an empty hint list
- unknown hints are preserved without error
- multiple known hints union and deduplicate context and gate suggestions
- hints never alter graph membership, ownership, parsing, or acceptance
- module identity accepts any nonempty string and never becomes a path
- every module owns only its prompt-directory `src/**`
- Rust, TypeScript, and TSX files receive extension-selected surface parsing
- unknown extensions commit as opaque attributed files
- `.md` with `module` is discovered as NAPL
- `.md` without `module` remains ordinary Markdown
- malformed NAPL Markdown produces a path-scoped diagnostic
- legacy `.napl` remains readable
- every repository-authored module is migrated to `.md`
- the LSP provides NAPL behavior for Markdown modules only
- one malformed prompt does not hide valid modules from status or query
- valid module work proceeds when unrelated prompts are malformed
- invalid dependency closures fail with every blocking path
- target-independent records reject old receipts under the new contract
- prompt moves update committed location without changing generation identity
- the todo React source commits under `src/**` and its security alerts close
- legacy React generated state is retired only through
  `napl init --migrate --apply`

The final battery is:

- `cd conformance && node --experimental-strip-types runner/cli.ts`
- `cargo test --workspace`
- `cargo clippy --workspace --all-targets`
- source equivalence tests
- generated-tree tests
- LSP smoke tests covering Markdown, legacy `.napl`, ordinary Markdown, and a
  mixed valid/invalid workspace
- `pnpm lint`
- `pnpm exec fallow audit --changed-since main --format json`
- `napl status` with every module clean

## Out of scope

- executing or enforcing suggested gates
- owning package manifests, lockfiles, build configuration, or deployment
- evaluating MDX, JavaScript expressions, or JSX in authored prose
- requiring a framework or language registry before source can be committed
- deriving framework scaffolds from hints
- changing the meaning of directive cases or attribution ranges
