# src/ Module Reference

This is the dependency-ordered inventory of the toolchain re-expressed as `.napl`
modules under `src/`. For each module it records its dependency layer, its
equivalence corpus, and whether the shipping implementation is a generated crate
or hand-written glue. The permanent hand-written remainder and the escape-hatch
list are inventoried in the closing sections.

The unit is a **module** (`rust/crates/napl-core/src/<m>.rs` or `schemas/<m>.rs`).
Each module's hand-written `#[cfg(test)] mod tests` suite is its **equivalence
corpus**: the exact input to output cases the generated code must reproduce
behaviorally, not byte- or type-identically.

Most hand-written module files no longer exist. The ones that only duplicated a
generated crate are deleted, and each such module's corpus now lives in
`src/equivalence/`. The surviving hand-written files are the permanent glue
inventoried in the closing section at the bottom of this file.

## The pure/IO split decides the layer order

`napl-core` is **entirely pure**: no module under `napl-core/src/` touches
`std::fs`, `std::process`, `std::io`, or `std::env`. It is deterministic
data-in/data-out logic, which is exactly what the behavioral-equivalence gate can
prove. This is why the generated napl-core modules are gated by per-function unit
corpora.

All **I/O lives one crate up**, in `napl-cli` (`cmd_*`, `fsutil`, `process`,
`paths`, `clock`) and in `napl-lsp` (the tower-lsp server). Those modules drive
filesystems, subprocesses, and a JSON-RPC loop; their corpus is the conformance
suite and the LSP integration tests, not per-function unit vectors.

All 23 `napl-core` modules and every extracted `napl-cli` pure core and I/O shell
ship as generated crates consumed by path. Conformance is 48/48 byte-identical
and the escape-hatch list is empty.

## napl-core (pure)

Dependency layers are the intra-crate dependency depth. Layer 1 is the pure leaves
with **no intra-crate dependency**. Layer _n_ depends only on layers `< n`. Every
`napl-core` module is pure, so the differentiator is dependency depth and corpus
size. All 23 modules are generated crates; each generated crate at layer _n_
path-deps the generated crate(s) at layers `< n` it composes on, never a
hand-written body.

### Layer 1: pure leaves (no intra-crate deps)

| Module                 | LOC | Unit tests | External crates | Status                     |
| ---------------------- | --: | ---------: | --------------- | -------------------------- |
| `body_lines`           | 111 |          5 | (none)          | generated, 5/5             |
| `extensions`           | 141 |          7 | (none)          | generated                  |
| `hash`                 |  44 |          4 | `sha2`, `hex`   | generated                  |
| `parse_output`         |  39 |          3 | (none)          | generated                  |
| `text_diff`            | 392 |         11 | (none)          | generated                  |
| `drift`                | 184 |          3 | (none)          | generated, 3/3             |
| `scanner`              | 634 |         12 | (none)          | generated, 12/12           |
| `targets`              | 272 |          6 | (none)          | generated, 9/9             |
| `guard`                | 189 |          5 | `serde`         | generated, 5/5             |
| `schemas::frontmatter` | 180 |          6 | (none)          | generated, 6/6             |
| `schemas::ir`          | 123 |          6 | (none)          | generated, 6/6             |
| `schemas::line_range`  | 159 |          8 | (none)          | generated, 8/8             |
| `schemas::ordered_map` | 163 |          4 | (none)          | generated, 4/4             |

Layer 1 is fully generated: 13/13 modules, 83 equivalence cases green.

### Layer 2: depends only on layer 1

Every generated layer-2 crate path-deps the generated layer-1 crate(s) it builds
on: it composes on the generated code, not on hand-written napl-core.

| Module                 | LOC | Unit tests | Intra-crate deps        | Status                                          |
| ---------------------- | --: | ---------: | ----------------------- | ----------------------------------------------- |
| `blame`                | 303 |         13 | `text_diff`             | generated, 13/13 (path-deps `text_diff`)        |
| `reverse`              | 297 |         12 | `body_lines`, `schemas` | generated, 12/12                                |
| `schemas::attribution` | 173 |          9 | `line_range`            | generated, 9/9 (path-deps `schemas_line_range`) |
| `schemas::lock`        | 290 |         19 | `extensions`            | generated, 20/20 (path-deps `extensions`)       |
| `schemas::map`         | 553 |         10 | `ordered_map`           | generated, 10/10 (path-deps `schemas_ordered_map`) |
| `schemas::ml`          | 185 |          8 | `line_range`            | generated, 8/8 (path-deps `schemas_line_range`) |

`blame` depends **only** on `text_diff`: its `BlameSourceEntry` is a blame-local
struct, not a `schemas::journal` type. (`schemas::journal` depends on `blame`, not
the reverse.)

Layer 2 is fully generated: 6/6 modules, 72 equivalence cases green.

### Layer 3: aggregates over layers 1 and 2

Every generated layer-3 crate path-deps the generated layer-1/2 crate(s) it builds
on.

| Module             | LOC | Unit tests | Builds on (generated crate)                                                   | Status         |
| ------------------ | --: | ---------: | ----------------------------------------------------------------------------- | -------------- |
| `schemas::journal` | 228 |          8 | `blame`, `text_diff`                                                          | generated, 8/8 |
| `incremental`      | 235 |          2 | `schemas_attribution`, `schemas_line_range`                                   | generated, 3/3 |
| `yaml`             | 535 |          9 | `schemas_attribution`, `schemas_ir`, `schemas_ml`, `schemas_line_range`       | generated, 9/9 (byte-exact block goldens) |
| `prompts`          | 523 |          7 | `schemas_attribution`, `schemas_frontmatter`, `schemas_line_range`, `targets` | generated, 14/14 (7 corpus + 7 byte-exact pins) |

`lib.rs` (23 LOC, 0 tests) is a pure re-export root and is not a generated unit.

`schemas::journal` pins the corrupt-line warning byte-for-byte
(`journal: skipping corrupt line {n} (invalid JSON)`, matching conformance
`34-journal-corrupt-line`): its prompt states the two-phase parse (arbitrary-JSON
syntax check first, giving `(invalid JSON)`; deserialize/validation failure second,
giving the same `journal: skipping corrupt line {n} ` prefix), so the generated
crate is a straight re-export adapter with no error-message seam. The equivalence
gate asserts the warning **text** (9/9). (`schemas::frontmatter` remains bridged:
its `FrontmatterError` is mapped to the pinned message text in the adapter, because
the generated `prompts` crate composes on `schemas_frontmatter::Frontmatter`.)

**napl-core: 23/23 modules generated, 190 equivalence cases green.** The shipping
binary runs generated code for all 23 modules; conformance is 48/48 byte-identical.

## napl-cli (I/O orchestration)

`napl-cli` is not behavioral-unit gated the way `napl-core` is: the command
handlers are gated by the **conformance corpus** (`conformance/`, 48 scenarios),
not per-function vectors. Each module splits into a **pure core** (a deterministic
data-in/data-out slice the equivalence harness can gate) and an **I/O shell** (the
filesystem/subprocess/orchestration plumbing gated by conformance byte-identity).
Both the pure cores and the shells now ship as generated crates, re-exported behind
unchanged call sites; the permanent hand-written remainder is the glue inventoried
in the closing section.

### Per-module pure/IO split

| Module                                         |   LOC | Pure core (generated as)                                                                                                                                                                                                       | I/O shell                                                                            | Pure unit tests |
| ---------------------------------------------- | ----: | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------ | --------------: |
| `clock`                                        |    65 | `iso_from_millis` (millis to ISO-8601) + civil-date math                                                                                                                                                                        | `now()` (reads wall clock / `NAPL_FIXED_NOW`)                                        |               3 |
| `paths`                                        |   126 | `resolve_paths` + `NaplPaths` + `rel_to` (path algebra)                                                                                                                                                                          | `find_prompt_files`/`walk` (readdir)                                                 |    1 (`rel_to`) |
| `statusclass`                                  |   213 | `FileStatus` + `StatusEntry` + `line`/`is_error` (render)                                                                                                                                                                        | `classify_prompt`/`detect_drift` (fs read + hash)                                    |               2 |
| `driftdetect`                                  |   146 | `reconstruct_file_content` (journal patch replay)                                                                                                                                                                                | `classify_file`/`detect_gen_drift` (fs read)                                         |               2 |
| `snapshot`                                     |   154 | `diff_snapshots` (hash diff) + `SnapshotFilter`/`make_filter`/`is_excluded_*` (exclusion predicate)                                                                                                                              | `walk`/`snapshot_hashes`/`snapshot_contents` (readdir)                               |               2 |
| `fsutil`                                       |    70 | mode constants only                                                                                                                                                                                                             | all (`read_opt`/`write`/`set_mode`/`exists`/`mkdir_parent`)                          |          0 pure |
| `error`                                        |    35 | msg-extraction from `SchemaError`                                                                                                                                                                                                | type + `From` trait glue over hand-written `SchemaError`/`io::Error`                 |               0 |
| `process`                                      |   435 | (none)                                                                                                                                                                                                                           | subprocess spawn + lockfile                                                          |          0 pure |
| `state`                                        |    89 | in-memory state                                                                                                                                                                                                                  | fs read/write glue over generated parsers                                            |               0 |
| `cmd_blame`                                    |   208 | `mode_str`/`format_blame_row`/`why_line`/`render_blame_gen` (byte-exact rendering)                                                                                                                                               | journal read + `blame_file` compute + printing                                       |               7 |
| `cmd_reconcile`                                |   269 | `editable_drifted`/`build_reconcile_files` (drift to reconcile-input derivation)                                                                                                                                                 | drift detect + agent run + journal/map writes                                        |               4 |
| `cmd_watch`                                    |   191 | `is_ignored` (ignored-dir path predicate)                                                                                                                                                                                        | watcher event loop + debounce + gen dispatch                                         |               2 |
| `cmd_gen`                                      | 1,133 | `gen_classify` (`is_source_file`/`first_meaningful_line`/`split_body_lines`), `gen_prompt_diff` (`compute_prompt_diff`), `gen_attribution_check` (`assert_attribution_sane`), `gen_mode` (`can_incremental` + `mode:` renderers) | process spawn + LLM derivation loops + fs/journal/manifest writes + `run_gen_locked` |              11 |
| `cmd_status`/`cmd_init`/`cmd_build`/`cmd_test` |  ~240 | orchestration (`cmd_status`/`cmd_init` compose on generated pure cores)                                                                                                                                                          | I/O + orchestration                                                                  |               0 |
| `main`                                         |   184 | (none)                                                                                                                                                                                                                           | arg parsing / dispatch                                                               |               0 |

`cmd_gen` (1133 LOC) is the generator orchestrator itself: the last module to
resolve into generated pure cores plus an irreducible I/O shell. The pure decision
logic of the generator becoming generated code is the true fixpoint.

### Generated napl-cli crates

Every extracted pure core and every I/O shell of `napl-cli` ships as a generated
crate, gated by that module's equivalence corpus (pure cores) or by conformance
byte-identity (shells), each converged on generation attempt 1 of 3, each swapped
in behind unchanged call sites.

| Generated crate      | Replaces (napl-cli surface)                                                              | Deps                                                                        | Gate                                     |
| -------------------- | ---------------------------------------------------------------------------------------- | --------------------------------------------------------------------------- | ---------------------------------------- |
| `clock_fmt`          | `clock::iso_from_millis`                                                                  | (none)                                                                       | equivalence 3/3 (byte-exact ISO strings) |
| `paths_core`         | `paths::{resolve_paths, NaplPaths, rel_to}`                                               | (none)                                                                       | equivalence 2/2                          |
| `statusclass_render` | `statusclass::{FileStatus, StatusEntry, line, is_error}`                                  | (none)                                                                       | equivalence 2/2 (byte-exact status lines)|
| `driftdetect_replay` | `driftdetect::reconstruct_file_content`                                                   | `schemas_journal`, `text_diff`                                              | equivalence 2/2                          |
| `snapshot_diff`      | `snapshot::diff_snapshots`                                                                | (none)                                                                       | equivalence 1/1                          |
| `snapshot_filter`    | `snapshot::{SnapshotFilter, make_filter, is_excluded_dir, is_excluded_file}`             | (none)                                                                       | equivalence 1/1                          |
| `watch_filter`       | `cmd_watch::{is_ignored, IGNORED_DIRS}`                                                   | (none)                                                                       | equivalence 2/2                          |
| `blame_render`       | `cmd_blame::{mode_str, format_blame_row, why_line, render_blame_gen}`                     | `blame`, `schemas_journal`                                                  | equivalence 7/7 (byte-exact blocks)      |
| `reconcile_derive`   | `cmd_reconcile::{editable_drifted, build_reconcile_files}`                                | `drift`, `prompts`, `text_diff`                                             | equivalence 4/4                          |
| `gen_classify`       | `is_source_file`, `first_meaningful_line`, `split_body_lines`                             | (none)                                                                       | equivalence 3/3                          |
| `gen_prompt_diff`    | `compute_prompt_diff`                                                                     | `incremental`                                                               | equivalence 2/2                          |
| `gen_attribution_check` | `assert_attribution_sane` (byte-exact error strings)                                  | `schemas_attribution`                                                       | equivalence 4/4                          |
| `gen_mode`           | `can_incremental` + the byte-exact `mode:` message renderers                             | (none)                                                                       | equivalence 2/2                          |
| `fsutil_io`          | `fsutil::{read_opt, mkdir_parent, write, set_mode, exists, *_MODE}`                       | (none)                                                                       | conformance (fs) + crate temp-file tests |
| `build_notice`       | `cmd_build::run` (the deprecation notice + exit 0)                                        | (none)                                                                       | conformance `04` + equivalence           |
| `discovery_core`     | `discovery::{declared_crate, find_duplicate_module, module_paths_from}`                   | `schemas_frontmatter`                                                       | conformance `27` + equivalence           |
| `process_run`        | `process::{run_command, run_agent, run_codex, run_custom, llm_complete, program_available, GenLock, RunOutput, is_alive, acquire_gen_lock*}` | (none)                              | conformance `25`,`51` + all gen/spawn     |
| `state_io`           | `state::{read_map, write_map, read_journal, append_journal_entry, read_lock, write_lock, default_lock, load_prompt_aliases}` | `fsutil_io`, `schemas_map`, `schemas_lock`, `schemas_journal`, `extensions` | conformance `25` + all gen               |
| `paths_walk`         | `paths::find_prompt_files`                                                                | `extensions`                                                               | broad discovery + crate walk test        |
| `snapshot_io`        | `snapshot::{snapshot_hashes, snapshot_contents}`                                          | `hash`, `snapshot_filter`                                                  | conformance `20`-`24`,`76`               |
| `statusclass_io`     | `statusclass::classify`                                                                   | `hash`, `schemas_map`, `statusclass_render`                                | conformance `20`-`24`                    |
| `driftdetect_io`     | `driftdetect::{classify_file, detect_gen_drift}`                                          | `drift`, `driftdetect_replay`, `hash`, `schemas_journal`, `schemas_map`, `text_diff` | conformance `23`,`28`-`29`,`35`,`60`-`61`,`72` |
| `healing_core`       | the pure move-match verdict (`lcs_len` + clean/drifted/ambiguous)                         | `text_diff`                                                                | conformance `28`,`29`,`35` + equivalence 8/8 |
| `healing_io`         | `healing::heal_moved_files`                                                               | `healing_core`, `hash`, `schemas_journal`, `schemas_map`, `targets`, `snapshot_io`, `snapshot_filter`, `driftdetect_replay`, `fsutil_io`, `paths_core`, `state_io` | conformance `28`,`29`,`35` |
| `cmd_test_io`        | `cmd_test::run`                                                                           | (composes on generated cli/core crates)                                     | conformance test-passthrough             |
| `cmd_init_io`        | `cmd_init::run`                                                                           | (composes on generated `guard`/`targets`)                                   | conformance `01`,`02`,`62`,`63`          |
| `cmd_blame_io`       | `cmd_blame::run`                                                                          | (composes on generated `blame`/`schemas_journal`)                           | conformance `30`-`33`                    |
| `cmd_status_io`      | `cmd_status::run` (injected `now` clock)                                                  | (composes on generated cli/core crates)                                     | conformance `20`-`24`                    |
| `cmd_reconcile_io`   | `cmd_reconcile::run` (injected `run_agent` closure + `now` clock)                         | `driftdetect_io`, `reconcile_derive`, `state_io`, `prompts`, `incremental`, `text_diff`, `hash`, `fsutil_io` | conformance `72`,`73`     |
| `cmd_watch_io`       | `cmd_watch::{run_once, run_loop}` (injected `run_gen` + `poll_event` + `running`)         | `watch_filter`, `extensions`                                               | conformance `80-watch-once`              |

`cmd_reconcile_io` owns the whole detect-amend-accept flow; the two behaviors it
cannot reach (the coding-agent run and the clock) cross as injected `&dyn Fn` refs.
`cmd_watch_io` captures the full debounce loop as spec, with three injected refs
(gen dispatch, the raw filesystem-event source, and the stop signal), leaving only
the `notify`/`ctrlc` wiring hand-written.

### Deps-enforcement gate

A gen-time gate rejects a generated module whose `Cargo.toml` `[dependencies]`
declares a **path dependency on a sibling member crate** that is not listed in the
prompt's `deps:` frontmatter (crates.io deps unpoliced; declared-but-unused
allowed; grouped/toolchain-owned crates skipped). The pure verdict is
`cargo_path_dep_crates` + `check_declared_deps`; only the `Cargo.toml` read is I/O
shell. Conformance scenario `81-gen-undeclared-dep` pins it. The paired prose
discipline for the `deps:` prompt sections: **WHERE** a dep exists (the "add a path
dep on a workspace sibling" enumeration) is redundant with `deps:` and is trimmed;
**HOW** to relate to it ("use its public API, do not reimplement its types or
logic") is load-bearing spec and stays.

### Generated-tree layout (Cargo workspace)

The generator's target dir is fixed at `.napl/src/rust/` per target, and generated
files are locked `0444`. The rust target adapter carries `workspace_layout = true`
and an `attribution_exclude_root_files` list; the toolchain writes and owns the
workspace root `Cargo.toml` (a virtual `[workspace]` manifest listing every member
crate), refreshing it on each gen so a new module is added as a member before its
`cargo test` runs. The root manifest is treated like the guard files
(AGENTS.md/CLAUDE.md): toolchain-owned, excluded from attribution (root-level only,
per-module `Cargo.toml` files stay attributed), not locked, not drift-checked.
Every module is a uniform member crate at `.napl/src/rust/<module>/`, and the in-gen
`cargo test` runs at the workspace root. The shared equivalence harness
(`src/equivalence/`) is the behavioral cross-module gate.

## napl-lsp (JSON-RPC server)

`napl-lsp` is gated by the LSP `integration` suite (12 tests) plus the four `ml`
unit tests. Every mixed module split into a pure transform and a thin read path.
The seven pure transforms are generated crates; the read shells sequence
filesystem reads (through the generated `lsp_state_io`) and pure-render calls
(through the generated pure crates), so they carry real logic and stay
hand-written. The read shells own the public entries `backend` calls, so
`backend.rs` needed zero edits.

Pure transforms (generated):

| Module               | LOC | Internal deps     | Character                          | Generated as             |
| -------------------- | --: | ----------------- | ---------------------------------- | ------------------------ |
| `convert`            |  61 | (none)            | position / URI / text conversions  | `lsp_convert`            |
| `classify`           | 114 | (none)            | prompt status; staged prepare/finish | `lsp_classify`         |
| `ml`                 | 144 | convert           | machine-layer diagnostics + hover  | `lsp_ml`                 |
| `context`            | 133 | convert           | body / span / order / blame labels | `lsp_context`            |
| `diagnostics_render` | 109 | convert, classify | frontmatter + status diagnostics   | `lsp_diagnostics_render` |
| `navigation_render`  |  77 | convert           | CodeLens + definition assembly     | `lsp_navigation_render`  |
| `hover_render`       | 164 | convert, context  | reverse / module / attribution md  | `lsp_hover_render`       |

Read shells (filesystem):

| Module        | LOC | Internal deps                                   | Character                      | Status                                          |
| ------------- | --: | ----------------------------------------------- | ------------------------------ | ----------------------------------------------- |
| `state`       | 210 | classify, context                               | `.napl/` load family + drift   | generated (`lsp_state_io`)                      |
| `diagnostics` |  69 | state, context, convert, ml, diagnostics_render | diagnostics read path          | hand-written shell (sequences reads + pure)     |
| `navigation`  | 216 | state, context, convert, navigation_render      | definition / references / lens | hand-written shell (sequences reads + pure)     |
| `hover`       | 177 | state, context, convert, ml, hover_render       | hover read path                | hand-written shell (sequences reads + pure)     |
| `backend`     | 226 | diagnostics, hover, navigation                  | `LanguageServer` impl          | hand-written (JSON-RPC surface, recorded gap)   |
| `lib` / `testkit` / `integration` | 262 | (entry / harness / corpus) | run(), fixtures, 12 tests | hand-written (entry / harness / corpus) |

`lsp_state_io` owns its own `std::fs` reads (workspace-root find, map read,
attribution/ml/ir load, the attribution-sources aggregate, mechanical/blame load,
generated-context resolution, prompt-file location read) and the YAML-to-JSON
bridge, composing on the generated pure lsp crates (`lsp_classify`, `lsp_context`)
plus generated `napl-core` crates. Its load-bearing sequences are spec'd exactly:
the staged classification runs `prepare` first, samples drift from disk **only**
when `Prepared::needs_drift()` and a record is present, then `finish`; `load_ml`
commits to the first readable machine-layer extension; `detect_drift` walks
per-target records in order, skipping unattributed targets, and reports the first
missing or hash-mismatched file.

## Escape-hatch list

Modules that stay hand-written because the current generator + prompt cannot
reproduce their behavior under the equivalence gate. A module leaves the list only
when its prompt drives a passing generation.

**The escape-hatch list is empty.** Every generated module converged on generation
attempt 1 of 3, including `schemas::journal` (the corrupt-line warning is pinned
byte-exactly as behavior prose plus a given/expect case, and the equivalence gate
asserts the warning text, 9/9). No module is left stale.

## Permanent-glue inventory

With every module body that merely duplicated a generated crate deleted, what stays
hand-written is the permanent glue the generated crates require. By responsibility:

- **Binary entry and dispatch:** `napl-cli/src/main.rs` (clap schema, `--version`,
  cwd resolution, dispatch) and `cmd_build.rs` (the deprecation notice).
- **Error bridging:** `error.rs` (`CliError`/`CliResult` mapping at every
  generated-crate seam).
- **Clock:** `clock.rs` (`now()` wall-clock / `NAPL_FIXED_NOW` read; the wall-clock
  branch is inherently untestable, only the fixed-now branch is exercised).
- **napl-cli I/O seam shells:** `cmd_gen.rs`, `cmd_reconcile.rs`, `cmd_watch.rs`,
  `process.rs`, `state.rs`. These are the CLI analog of the LSP read shells: they
  sequence I/O, dispatch, the OS watcher, and inject the seams the generated pure
  crates require. They are glue by the same sequence-and-inject responsibility, so
  they are kept.
- **napl-core facades and bridges:** `lib.rs` (the public module surface, aliased to
  `pub use gen_X as X`), `schemas/mod.rs` (the schemas facade plus `SchemaError`),
  and `extensions.rs` (the `Vec<String>` versus `&str` type-seam bridge).
- **schemas bridging submodules:** `frontmatter.rs`, `ir.rs`, `map.rs`, `lock.rs`,
  `ml.rs`, `attribution.rs`, each of which maps a generated error enum onto
  `SchemaError` and/or normalizes `LineRange`.
- **scanner.rs, the rename bridge:** `pub use gen_scanner::{... scan as
  scan_document ...}`. The generated crate names the entry `scan`; consumers
  (`hover`, `navigation`, wasm) expect `scan_document`. A whole-crate alias cannot
  carry the rename, so `scanner.rs` stays as an explicit bridge file, the same class
  as `extensions.rs`.
- **napl-lsp glue shells:** `backend.rs`, `lib.rs`, `hover.rs`, `navigation.rs`,
  `diagnostics.rs`. Each still sequences reads and pure-render calls, so it carries
  real logic and stays.
- **Test-only surfaces:** `napl-core/tests/cross_check.rs` (the TS-fixture
  cross-check, driven through the facade), `napl-lsp/src/integration.rs`,
  `napl-lsp/src/testkit.rs`, and `napl-lsp/tests/never_writes_state.rs`.
- **Build wiring:** all `Cargo.toml` manifests, workspace membership, lockfiles.

The residual hand-written surface is this glue inventory and nothing else: **3,933
LOC across 28 files**, split `napl-core` **1,380** (facades, the schema error/type
bridges, `scanner`, `cross_check`), `napl-cli` **970** (entry, error, clock, and the
five I/O seam shells, `cmd_gen.rs` now a 207-LOC shell), and `napl-lsp` **1,583** (the
JSON-RPC server shells plus harness and corpus). Every other `.rs` body that once
lived under `rust/crates/` is now a generated crate under `src/.napl/src/rust/`,
consumed by path. `lib.rs` and `schemas/mod.rs` alias the generated crates directly.

### Backlog

`napl-cli/Cargo.toml` carries two path-deps unused by any `napl-cli` source file,
`discovery_core` and `healing_io`. Both are pre-existing and are noted here as
backlog.
