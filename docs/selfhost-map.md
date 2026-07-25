# Self-Host Module Map — the campaign tracker

This is the dependency-ordered inventory of the toolchain being re-expressed as
`.napl` modules. It is the tracker for the self-host campaign: every module the
stage0 binary must eventually regenerate from prose, ordered so a generated
module is only depended on by a later gen once it has passed its equivalence
gate.

The unit of self-hosting is a **module** (`rust/crates/napl-core/src/<m>.rs` or
`schemas/<m>.rs`). Each module's hand-written `#[cfg(test)] mod tests` suite is
its **equivalence corpus** — the exact input→output cases the generated code must
reproduce (behaviorally, not byte- or type-identically).

After **rust-final** most of these hand-written module files no longer exist: the
ones that only duplicated a generated crate are deleted, and each such module's
corpus now lives in `selfhost/equivalence/`. The surviving hand-written files are
the permanent glue inventoried in the closing section at the bottom of this file.

## The pure/IO split decides the phase order

`napl-core` is **entirely pure**: no module under `napl-core/src/` touches
`std::fs`, `std::process`, `std::io`, or `std::env`. It is deterministic
data-in/data-out logic, which is exactly what the behavioral-equivalence gate can
prove. This is why the whole self-host campaign starts and lives in `napl-core`.

All **I/O lives one crate up**, in `napl-cli` (`cmd_*`, `fsutil`, `process`,
`paths`, `clock`) and in `napl-lsp` (the tower-lsp server). Those modules drive
filesystems, subprocesses, and a JSON-RPC loop; their "corpus" is the conformance
suite and the LSP integration tests, not per-function unit vectors. They are a
**later phase** and are inventoried here only for completeness.

## Stage1 swap-in status (SHIPPING)

Phase 1 is not just self-hosted in the harness — it is **swapped in**: the shipping
`napl` binary now runs the generated crates. `napl-core`'s hand-written module
bodies are deleted and replaced by thin adapters over the generated crates
(cross-workspace path-deps; `selfhost/` untouched). **All 23 of 23 modules run
generated code; conformance is 40/40 byte-identical; the escape-hatch list is
empty.**

- **`schemas::journal` — escape-hatch CLEARED.** The generated `read_journal_str`
  previously emitted corrupt-line warning text (`"line 2: expected ident …"`)
  diverging from what conformance `34-journal-corrupt-line` pins byte-for-byte
  (`journal: skipping corrupt line 2 (invalid JSON)`). The `schemas_journal.napl`
  prompt now pins that exact warning as behavior prose plus a byte-exact given/
  expect case, and describes the two-phase parse (arbitrary-JSON syntax check
  first → `(invalid JSON)`; deserialize/validation failure second → the same
  `journal: skipping corrupt line {n} ` prefix). Re-genned on **attempt 1/3**, the
  generated crate now produces the pinned bytes, so `schemas::journal` is a
  straight re-export adapter (no error-message seam) and ships. The equivalence
  gate was extended to assert the warning **text** (9/9, was 8/8).
  (`schemas::frontmatter` remains bridged — its `FrontmatterError` is mapped to the
  pinned message text in the adapter, because the generated `prompts` crate
  composes on `schemas_frontmatter::Frontmatter`.)

See `selfhost.md` → "Stage1 swap-in — DONE" and "Journal escape-hatch cleared +
Phase 2 opened" for the workspace-membership call, the adapter seam catalog, and
the full gate numbers.

## Phase 1 — `napl-core` (pure; the active campaign)

Waves are dependency layers. Wave 1 = pure leaves with **no intra-crate
dependency**. Wave _n_ depends only on waves `< n`. Every `napl-core` module is
pure, so the "pure/IO" axis is uniform here; the differentiator is dependency
depth and corpus size.

### Wave 1 — pure leaves (no intra-crate deps)

| Module                 | LOC | Unit tests | External crates | Self-host status                                                |
| ---------------------- | --: | ---------: | --------------- | --------------------------------------------------------------- |
| `body_lines`           | 111 |          5 | —               | **done** (pilot, re-genned as workspace member in slice 2, 5/5) |
| `extensions`           | 141 |          7 | —               | **done** (slice 1)                                              |
| `hash`                 |  44 |          4 | `sha2`, `hex`   | **done** (slice 1)                                              |
| `parse_output`         |  39 |          3 | —               | **done** (slice 1)                                              |
| `text_diff`            | 392 |         11 | —               | **done** (slice 1)                                              |
| `drift`                | 184 |          3 | —               | **done** (slice 2, 3/3)                                         |
| `scanner`              | 634 |         12 | —               | **done** (slice 2, 12/12)                                       |
| `targets`              | 272 |          6 | —               | **done** (slice 2, 9/9 — corpus grew with the workspace fields) |
| `guard`                | 189 |          5 | `serde`         | **done** (slice 2, 5/5)                                         |
| `schemas::frontmatter` | 180 |          6 | —               | **done** (slice 2, 6/6)                                         |
| `schemas::ir`          | 123 |          6 | —               | **done** (slice 2, 6/6)                                         |
| `schemas::line_range`  | 159 |          8 | —               | **done** (slice 2, 8/8)                                         |
| `schemas::ordered_map` | 163 |          4 | —               | **done** (slice 2, 4/4)                                         |

Wave 1 is fully self-hosted: **13/13 modules**, 83 equivalence cases green.

Waves 1–3 together: **23/23 modules, 189 equivalence cases green**, escape-hatch
list still empty — all of `napl-core` self-hosts (phase 1 complete).

### Wave 2 — depends only on wave 1

Wave 2 is fully self-hosted: **6/6 modules, 72 equivalence cases green** (slice 3),
each generated on attempt 1 of 3. Every generated wave-2 crate **path-deps the
generated wave-1 crate(s)** it builds on — it composes on the generated code, not
on hand-written napl-core.

| Module                 | LOC | Unit tests | Intra-crate deps        | Self-host status                                                                                            |
| ---------------------- | --: | ---------: | ----------------------- | ----------------------------------------------------------------------------------------------------------- |
| `blame`                | 303 |         13 | `text_diff`             | **done** (slice 3, 13/13 — path-deps generated `text_diff`)                                                 |
| `reverse`              | 297 |         12 | `body_lines`, `schemas` | **done** (slice 3, 12/12 — path-deps generated `body_lines` + `schemas_attribution` + `schemas_line_range`) |
| `schemas::attribution` | 173 |          9 | `line_range`            | **done** (slice 3, 9/9 — path-deps generated `schemas_line_range`)                                          |
| `schemas::lock`        | 290 |         19 | `extensions`            | **done** (slice 3, 20/20 — path-deps generated `extensions`; +1 empty-model case)                           |
| `schemas::map`         | 553 |         10 | `ordered_map`           | **done** (slice 3, 10/10 — path-deps generated `schemas_ordered_map`)                                       |
| `schemas::ml`          | 185 |          8 | `line_range`            | **done** (slice 3, 8/8 — path-deps generated `schemas_line_range`)                                          |

`blame` was confirmed to depend **only** on `text_diff`: its `BlameSourceEntry`
is a blame-local struct, not a `schemas::journal` type, so no wave-3 journal
pull-forward was needed. (`schemas::journal` depends on `blame`, not the reverse.)

### Wave 3 — aggregates over waves 1–2

Wave 3 is fully self-hosted: **4/4 modules, 34 equivalence cases green** (slice 4),
each generated on **attempt 1 of 3**. Every generated wave-3 crate path-deps the
generated wave-1/2 crate(s) it builds on.

| Module             | LOC | Unit tests | Builds on (generated crate)                                                   | Self-host status                                                                                                |
| ------------------ | --: | ---------: | ----------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| `schemas::journal` | 228 |          8 | `blame`, `text_diff`                                                          | **done** (slice 4, 8/8) — **escape-hatch at stage1 swap-in** (warning-text divergence; hand-written body ships) |
| `incremental`      | 235 |          2 | `schemas_attribution`, `schemas_line_range`                                   | **done** (slice 4, 3/3 — 2 corpus + 1 composition case)                                                         |
| `yaml`             | 535 |          9 | `schemas_attribution`, `schemas_ir`, `schemas_ml`, `schemas_line_range`       | **done** (slice 4, 9/9 — byte-exact block goldens)                                                              |
| `prompts`          | 523 |          7 | `schemas_attribution`, `schemas_frontmatter`, `schemas_line_range`, `targets` | **done** (slice 4, 14/14 — 7 corpus + 7 byte-exact pins)                                                        |

`lib.rs` (23 LOC, 0 tests) is a pure re-export root and is not a self-host unit.

**Phase 1 (`napl-core`) is COMPLETE: 23/23 modules, 190 equivalence cases green,
every module converged on attempt 1** — and now **FULLY SWAPPED IN**: the shipping
binary runs generated code for all 23 of 23 modules, conformance 40/40
byte-identical, escape-hatch list empty (`schemas::journal` cleared — see the
stage1 status section above). See `selfhost.md` → "Stage1 swap-in — DONE" and
"Journal escape-hatch cleared + Phase 2 opened".

## Phase 2 — `napl-cli` (I/O orchestration; OPEN, batches 1–2 swapped in)

Phase 2 is not behavioral-unit self-hostable the way `napl-core` is — the command
handlers are gated by the **conformance corpus** (`conformance/`, 40 scenarios),
not per-function vectors. But most I/O modules wrap a **pure core** that can be
extracted, generated, and gated by that module's existing pure unit tests. The
discipline is the campaign's: **extract-pure-core, keep-thin-I/O-shell** — split
each module so the deterministic data-in/data-out logic lives in a function the
generated crate can replace, keep the filesystem/subprocess plumbing hand-written
in the shell, and swap the generated pure core in behind the shell's call sites.

**Gate strategy.** The conformance corpus is the behavioral spec for the `cmd_*`
handlers (the fake-agent harness makes gens deterministic); the per-module pure
unit corpora are the equivalence gate for the extracted cores. A pure-core
extraction refactor must keep conformance byte-identical **before** the generated
swap; then the swap must keep it byte-identical again.

### Per-module pure/IO split (the plan)

| Module                                         |   LOC | Pure core (self-host unit)                                                                                                                                                                                                       | I/O shell (stays hand-written)                                                       | Pure unit tests | Status                                                                                              |
| ---------------------------------------------- | ----: | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------ | --------------: | --------------------------------------------------------------------------------------------------- |
| `clock`                                        |    65 | `iso_from_millis` (millis → ISO-8601) + civil-date math                                                                                                                                                                          | `now()` (reads wall clock / `NAPL_FIXED_NOW`)                                        |               3 | **swapped** (`clock_fmt`, batch 1)                                                                  |
| `paths`                                        |   126 | `resolve_paths` + `NaplPaths` + `rel_to` (path algebra)                                                                                                                                                                          | `find_prompt_files`/`walk` (readdir)                                                 |    1 (`rel_to`) | **swapped** (`paths_core`, batch 1)                                                                 |
| `statusclass`                                  |   213 | `FileStatus` + `StatusEntry` + `line`/`is_error` (render)                                                                                                                                                                        | `classify_prompt`/`detect_drift` (fs read + hash)                                    |               2 | **swapped** (`statusclass_render`, batch 1)                                                         |
| `driftdetect`                                  |   146 | `reconstruct_file_content` (journal patch replay)                                                                                                                                                                                | `classify_file`/`detect_gen_drift` (fs read)                                         |               2 | **swapped** (`driftdetect_replay`, batch 1 — composes on generated `schemas_journal` + `text_diff`) |
| `snapshot`                                     |   154 | `diff_snapshots` (hash diff) + `SnapshotFilter`/`make_filter`/`is_excluded_*` (exclusion predicate)                                                                                                                              | `walk`/`snapshot_hashes`/`snapshot_contents` (readdir)                               |               2 | **swapped** (`snapshot_diff` batch 1; `snapshot_filter` batch 2)                                    |
| `fsutil`                                       |    70 | — (only the mode constants are pure; every fn is fs I/O)                                                                                                                                                                         | all (`read_opt`/`write`/`set_mode`/`exists`/`mkdir_parent`)                          |          0 pure | **shell** (no pure slice with a unit test)                                                          |
| `error`                                        |    35 | msg-extraction from `SchemaError`                                                                                                                                                                                                | type + `From` trait glue over hand-written `SchemaError`/`io::Error`                 |               0 | **shell** (inseparable from caller types)                                                           |
| `process`                                      |   435 | —                                                                                                                                                                                                                                | subprocess spawn + lockfile (all 4 tests are fs I/O)                                 |          0 pure | **shell**                                                                                           |
| `state`                                        |    89 | in-memory state                                                                                                                                                                                                                  | —                                                                                    |               0 | **shell**                                                                                           |
| `cmd_blame`                                    |   208 | `mode_str`/`format_blame_row`/`why_line`/`render_blame_gen` (byte-exact rendering)                                                                                                                                               | journal read + `blame_file` compute + printing                                       |               7 | **swapped** (`blame_render`, batch 2 — composes on generated `blame` + `schemas_journal`)           |
| `cmd_reconcile`                                |   269 | `editable_drifted`/`build_reconcile_files` (drift → reconcile-input derivation)                                                                                                                                                  | drift detect + agent run + journal/map writes                                        |               4 | **swapped** (`reconcile_derive`, batch 2 — composes on generated `drift` + `prompts` + `text_diff`) |
| `cmd_watch`                                    |   191 | `is_ignored` (ignored-dir path predicate)                                                                                                                                                                                        | watcher event loop + debounce + gen dispatch                                         |               2 | **swapped** (`watch_filter`, batch 2)                                                               |
| `cmd_gen`                                      | 1,133 | `gen_classify` (`is_source_file`/`first_meaningful_line`/`split_body_lines`), `gen_prompt_diff` (`compute_prompt_diff`), `gen_attribution_check` (`assert_attribution_sane`), `gen_mode` (`can_incremental` + `mode:` renderers) | process spawn + LLM derivation loops + fs/journal/manifest writes + `run_gen_locked` |              11 | **batch 3 — 4 pure cores swapped** (shell ~1,088 LOC)                                               |
| `cmd_status`/`cmd_init`/`cmd_build`/`cmd_test` |  ~240 | orchestration (`cmd_status`/`cmd_init` compose on already-swapped pure cores; no separable untested slice)                                                                                                                       | I/O + orchestration                                                                  |               0 | **shell** (conformance-gated)                                                                       |
| `main`                                         |   184 | —                                                                                                                                                                                                                                | arg parsing / dispatch                                                               |               0 | **shell**                                                                                           |

`cmd_gen` (1133 LOC) is the stage0 orchestrator itself — the last thing to
self-host, and the true fixpoint when it does. The shells shrink as more pure cores
are extracted; a module is only "shell" until its next pure slice grows a unit test.

### Batch 1 — the low-risk leaves (DONE, all swapped in)

Five pure cores generated from behavior-prose prompts in `selfhost/`, each
converged on **attempt 1 of 3**, each gated by that module's exact hand-written
pure unit corpus in the shared equivalence harness, each swapped into `napl-cli`
behind its existing call sites (thin re-export; hand-written pure body deleted;
the unit corpus rides along as the regression net):

| Generated crate      | Replaces (napl-cli module's pure slice)                  | Deps                           | Equivalence                                |
| -------------------- | -------------------------------------------------------- | ------------------------------ | ------------------------------------------ |
| `clock_fmt`          | `clock::iso_from_millis`                                 | —                              | 3/3 (byte-exact ISO strings)               |
| `paths_core`         | `paths::{resolve_paths, NaplPaths, rel_to}`              | —                              | 2/2 (rel_to + full layout)                 |
| `statusclass_render` | `statusclass::{FileStatus, StatusEntry, line, is_error}` | —                              | 2/2 (byte-exact status lines)              |
| `driftdetect_replay` | `driftdetect::reconstruct_file_content`                  | `schemas_journal`, `text_diff` | 2/2 (composes on generated phase-1 crates) |
| `snapshot_diff`      | `snapshot::diff_snapshots`                               | —                              | 1/1                                        |

**Batch-1 evidence:** `driftdetect_replay` is the notable one — a phase-2 pure core
composing on **generated phase-1** crates by path (`schemas_journal::JournalEntry`
inputs, `text_diff::{parse_hunks, apply_hunks}` replay). Because napl-core already
re-exports `schemas_journal::JournalEntry` (JOB A) and both crates path-dep the same
`schemas_journal`, the types unify and the shell passes `&[napl_core::schemas::
JournalEntry]` straight through. No extraction refactor was needed: each pure core
was already a cleanly separable function/type in its module, so the swap is a
re-export behind the unchanged call sites, and conformance stayed 40/40
byte-identical across every swap.

### Batch 2 — the derivation/render slices (DONE, all swapped in)

Four more pure cores generated from behavior-prose prompts, each converged on
**attempt 1 of 3**, each gated by that module's hand-written pure unit corpus in the
shared equivalence harness, each swapped into `napl-cli` behind its existing call
sites (thin re-export; hand-written pure body deleted; the unit corpus kept as the
regression net). Three of the four modules had **no** prior unit tests, so a
meaningful corpus was added first (test-only, conformance byte-identical), then an
extraction refactor split the pure core from the I/O shell (conformance byte-
identical again) before the generated swap:

| Generated crate    | Replaces (napl-cli pure slice)                                               | Extraction?                                                                        | Deps                            | Equivalence             |
| ------------------ | ---------------------------------------------------------------------------- | ---------------------------------------------------------------------------------- | ------------------------------- | ----------------------- |
| `snapshot_filter`  | `snapshot::{SnapshotFilter, make_filter, is_excluded_dir, is_excluded_file}` | added direct filter unit test; made predicates `pub`                               | —                               | 1/1                     |
| `blame_render`     | `cmd_blame::{mode_str, format_blame_row, why_line, render_blame_gen}`        | added 7-case corpus; extracted `render_blame_gen` (was inline `blame_gen` I/O)     | `blame`, `schemas_journal`      | 7/7 (byte-exact blocks) |
| `watch_filter`     | `cmd_watch::{is_ignored, IGNORED_DIRS}`                                      | added 2-case corpus                                                                | —                               | 2/2                     |
| `reconcile_derive` | `cmd_reconcile::{editable_drifted, build_reconcile_files}`                   | added 4-case corpus; extracted the two helpers (were inline in the reconcile loop) | `drift`, `prompts`, `text_diff` | 4/4                     |

**Batch-2 evidence:** `blame_render` and `reconcile_derive` are the notable ones —
two more **phase-2** pure cores composing on **generated phase-1** crates by path.
`blame_render` renders `blame::BlameLine` rows and `schemas_journal::JournalEntry`
gen-summaries byte-exactly (the `render_blame_gen` block is a single joined string
the shell prints with one `println!`); `reconcile_derive` filters
`drift::DriftedFile`s and builds `prompts::ReconcileFile`s with a
`text_diff::unified_diff("", current)` empty-baseline fallback. Because napl-core
re-exports the same generated types and every crate path-deps the same siblings, the
types unify and each shell passes its already-read data straight through. The only
new discipline vs. batch 1 was that three of the four modules needed a corpus and an
extraction refactor first (batch 1's slices were already cleanly separable); every
extraction kept conformance 40/40 byte-identical **before** the swap, and every swap
kept it byte-identical again.

`error` was re-weighed and **declined again**: its only pure logic is the
`From<SchemaError>` message extraction (`Deserialize(m) | Validation(m) => m`), which
is trait glue inseparable from the hand-written `SchemaError`/`io::Error` caller
types — no separable pure core with a behavioral corpus. `cmd_status`/`cmd_init` were
surveyed and have no separable untested pure slice (they already compose on
batch-1/stage1 pure cores; their remaining logic is fs orchestration).

### Remaining hand-written shell in `napl-cli` (after batch 2)

3,437 LOC total across 18 modules; the pure cores of six are now generated crates
re-exported behind unchanged shells. Hand-written LOC left, by module:

| Module                                  |    LOC | Character                                                                                                       |
| --------------------------------------- | -----: | --------------------------------------------------------------------------------------------------------------- |
| `cmd_gen`                               | ~1,088 | the stage0 orchestrator — 4 pure cores now generated (batch 3); shell is the irreducible I/O + `run_gen_locked` |
| `process`                               |    435 | subprocess spawn + lockfile (all I/O)                                                                           |
| `cmd_reconcile`                         |    269 | reconcile orchestration shell (pure derivation swapped to `reconcile_derive`)                                   |
| `cmd_blame`                             |    208 | blame I/O shell (pure rendering swapped to `blame_render`)                                                      |
| `cmd_watch`                             |    191 | watcher loop shell (pure predicate swapped to `watch_filter`)                                                   |
| `main`                                  |    184 | arg parsing / dispatch                                                                                          |
| `statusclass`                           |    168 | fs classifier shell (pure render swapped to `statusclass_render`, batch 1)                                      |
| `cmd_init`                              |    162 | scaffold I/O (composes on generated `guard`/`targets`)                                                          |
| `snapshot`                              |    154 | fs walk shell (pure diff + filter swapped to `snapshot_diff`/`snapshot_filter`)                                 |
| `driftdetect`                           |    138 | fs classifier shell (pure replay swapped to `driftdetect_replay`, batch 1)                                      |
| `state`                                 |     89 | in-memory state + fs read/write glue                                                                            |
| `paths`                                 |     83 | path shell (pure algebra swapped to `paths_core`, batch 1)                                                      |
| `fsutil`                                |     70 | fs primitives (all I/O)                                                                                         |
| `clock`                                 |     47 | wall-clock read (pure format swapped to `clock_fmt`, batch 1)                                                   |
| `error`                                 |     35 | error type + `From` glue (inseparable from caller types)                                                        |
| `cmd_test` / `cmd_status` / `cmd_build` |     71 | thin command shells                                                                                             |

The `cmd_*` handlers, `process`, `fsutil`, `error`, `state`, and `main` stay
hand-written shells; the next pure-core extractions with real corpora are scarce
outside `cmd_gen`, which is conformance-gated orchestration and the true fixpoint
when it self-hosts.

### Batch 3 — the `cmd_gen` decomposition (the fixpoint push)

`cmd_gen.rs` (1,133 LOC) is the stage0 orchestrator itself. Batch 3 surveys it
function-by-function into (a) **pure decision/derivation slices** the equivalence
harness can gate, and (b) the **irreducible I/O shell** (process spawn, fs, LLM
calls, journal writes) that stays hand-written. The pure decision logic _of the
generator_ becoming generated code is the true-fixpoint push.

**The decomposition table.** Every `cmd_gen.rs` function classified; LOC approximate.

| Function                                                          | LOC | Class                     | Pure core / notes                                                                                                                                                                                            |
| ----------------------------------------------------------------- | --: | ------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `run`                                                             |  24 | shell                     | lock read, engine resolve, gen-lock, prints the `generated N, skipped M` summary line (byte-load-bearing)                                                                                                    |
| `to_posix`                                                        |   3 | pure (trivial)            | path-separator replace; too small to slice                                                                                                                                                                   |
| `first_meaningful_line`                                           |  10 | **PURE slice**            | description extraction from a prompt body (strip `#`, trim, first non-empty, 120-char cap) → `gen_classify`                                                                                                  |
| `is_source_file`                                                  |  12 | **PURE slice**            | source-file classification (extension set, `.config.*` exclusion) → `gen_classify`                                                                                                                           |
| `split_body_lines`                                                |   6 | **PURE slice**            | CRLF-aware line split → `gen_classify`                                                                                                                                                                       |
| `build_numbered_files`                                            |  31 | shell (pure fmt core)     | `std::fs::read_to_string` per file; the `is_source_file` gate + cap constants are the pure part                                                                                                              |
| `load_prior_body` / `load_prior_attribution` / `write_prior_body` |  22 | shell                     | fs read/write + parse                                                                                                                                                                                        |
| `collect_summaries`                                               |  21 | shell (pure core)         | fs read; pure core is `first_meaningful_line` + rel keying                                                                                                                                                   |
| `yaml_to_json`                                                    |   5 | shell-glue                | serde bridge                                                                                                                                                                                                 |
| `build_task`                                                      |  14 | pure dispatch             | thin match over `prompts` builders                                                                                                                                                                           |
| `build_task_builder`                                              |  68 | shell + **PURE decision** | full-vs-incremental **mode selection** (`can_incremental` predicate + the `mode:` message lines, byte-load-bearing) → `gen_mode`; the rest is fs (load prior) + generated `incremental` calls + path algebra |
| `unlock_files` / `lock_attributed`                                |  14 | shell                     | `set_mode` fs I/O                                                                                                                                                                                            |
| `run_attempts`                                                    |  27 | shell                     | coding-agent spawn + test-command run (attempt accounting is I/O-bound)                                                                                                                                      |
| `retry_for_change`                                                |  15 | shell                     | agent spawn                                                                                                                                                                                                  |
| `derive_ir`                                                       |  46 | shell                     | `llm_complete` loop                                                                                                                                                                                          |
| `assert_attribution_sane`                                         |  16 | **PURE slice**            | attribution sanity check with byte-exact error strings → `gen_attribution_check`                                                                                                                             |
| `derive_attribution_gated`                                        |  62 | shell + pure              | `llm_complete` retry loop; the pure gate is `assert_attribution_sane` (sliced out)                                                                                                                           |
| `derive_ml` / `try_derive_ml` / `write_ml`                        |  86 | shell                     | `llm_complete` + fs write                                                                                                                                                                                    |
| `enforce_no_op`                                                   |  37 | shell + pure decision     | `has_no_op` decision + failure-reason string is pure (candidate `gen_no_op`); wraps fs writes                                                                                                                |
| `run_gen_locked`                                                  | 360 | shell                     | the top-level I/O orchestrator                                                                                                                                                                               |
| `record_journal`                                                  |  35 | shell                     | journal append + print                                                                                                                                                                                       |
| `build_journal_files`                                             |  31 | shell                     | fs read + `file_patch` (generated)                                                                                                                                                                           |
| `compute_prompt_diff`                                             |   6 | **PURE slice**            | prompt-diff derivation over generated `incremental::diff_body_lines` → `gen_prompt_diff`                                                                                                                     |
| `write_guard_files`                                               |   7 | shell                     | fs write                                                                                                                                                                                                     |
| `member_crate_dirs`                                               |  15 | shell                     | `read_dir`                                                                                                                                                                                                   |
| `refresh_workspace_manifest`                                      |  22 | shell + pure decision     | member-set merge (add-current/sort/dedup) is pure; wraps fs write + generated `workspace_manifest_toml`                                                                                                      |

**Pure slices generated this batch (4), all converged on attempt 1 of 3, all
swapped in:**

| Slice (generated crate) | Extracts                                                                                  | Deps                  | Equivalence |
| ----------------------- | ----------------------------------------------------------------------------------------- | --------------------- | ----------- |
| `gen_classify`          | `is_source_file` (+`SOURCE_FILE_EXTENSIONS`), `first_meaningful_line`, `split_body_lines` | —                     | **3/3**     |
| `gen_prompt_diff`       | `compute_prompt_diff`                                                                     | `incremental`         | **2/2**     |
| `gen_attribution_check` | `assert_attribution_sane` (byte-exact error strings)                                      | `schemas_attribution` | **4/4**     |
| `gen_mode`              | `can_incremental` + the byte-exact `mode:` message renderers                              | —                     | **2/2**     |

`gen_prompt_diff` and `gen_attribution_check` are the notable ones: two more
phase-2 pure cores composing on **generated phase-1** crates by path
(`incremental::diff_body_lines`; `schemas_attribution::{Attribution,
AttributionEntry}`), the types unifying with the napl-core re-exports so the shell
passes its data straight through. One seam: the generated `gen_mode::
full_mode_message` takes `FullModeReason` **by value** where the hand-written
helper took it by reference — bridged at the three call sites (pass by value); the
equivalence is behavioral (identical strings). Only `gen_mode` needed an
extraction refactor first (the `can_incremental` predicate and the `mode:` lines
were inlined in `build_task_builder`); the other three were already separable
functions, so the swap is a bare re-export behind unchanged call sites. Every
extraction and swap kept conformance 40/40 byte-identical.

**Deferred / declined:** `gen_no_op` (the `has_no_op` decision is pure but small and
tightly wrapped in `enforce_no_op`'s fs writes — a later extraction); the
workspace-member-set merge (pure but a two-line sort/dedup with no independent
corpus); `run_gen_locked`/`run_attempts`/`derive_*`/journal/fs helpers are the
**irreducible I/O shell** and stay hand-written.

**`state.rs` — surveyed, declined (honestly).** Every reader/writer (`read_map`,
`write_map`, `read_journal`, `append_journal_entry`, `read_lock`, `write_lock`,
`load_prompt_aliases`) is fs I/O; the pure cores they wrap (`parse_map`,
`read_journal_str`, `parse_lock`, `resolve_prompt_aliases`, `next_gen_number`) are
**already generated** phase-1 `napl-core` modules. `default_lock()` is pure but is
a literal constructor of an `HlLock` from schema constants (`DEFAULT_MODEL`,
`Backend::ClaudeCli`, `default_agent_config()`) — schema glue with no derivation or
branching and no independent behavioral corpus, the same class as `error` (declined
in batches 1–2). No corpus-worthy pure slice; `state.rs` stays a shell.

After batch 3 the `cmd_gen.rs` hand-written shell is **~1,088 LOC** (down from
1,133; +137 LOC of unit corpus rides along as the regression net). The remaining
shell is the irreducible I/O: process spawn (`run_attempts`, `retry_for_change`),
LLM derivation loops (`derive_ir`, `derive_attribution_gated`, `derive_ml`), fs
reads/writes (numbered-files, prior-body/attribution, journal, guard, manifest),
and the top-level `run_gen_locked` orchestrator.

## Phase 3 — `napl-lsp` (JSON-RPC server; later)

Gated by the LSP `integration` suite (12 tests) plus the four `ml` unit tests.
L0 (2026-07-25) split every mixed module into a pure transform and a thin read
path, no behavior change, existing tests unmodified. Survey correction: the rev-2
plan claimed `diagnostics` was already pure, but its `compute` reads the map, runs
drift detection, and loads the machine layer, so it split like the rest. Only
`convert` and `ml` were pure before L0. Post-extraction there are seven pure
transforms (the L1 targets) over four read shells that keep all filesystem access
in the `state` load family. The read shells own the public entries `backend`
calls (`hover::hover`, `navigation::definition/references/code_lens`,
`diagnostics::compute`), so `backend.rs` needed zero edits.

The order below is leaves first, verified against the actual `use crate::` edges.

Pure transforms (L1 targets):

| Module               | LOC | Internal deps     | Character                          | Status                                     |
| -------------------- | --: | ----------------- | ---------------------------------- | ------------------------------------------ |
| `convert`            |  61 | (none)            | position / URI / text conversions  | **generated** (`lsp_convert`, batch L1a)   |
| `classify`           | 114 | (none)            | prompt status; staged prepare/finish | **generated** (`lsp_classify`, batch L1a) |
| `ml`                 | 144 | convert           | machine-layer diagnostics + hover  | **generated** (`lsp_ml`, batch L1b)        |
| `context`            | 133 | convert           | body / span / order / blame labels | **generated** (`lsp_context`, batch L1b)   |
| `diagnostics_render` | 109 | convert, classify | frontmatter + status diagnostics   | **generated** (`lsp_diagnostics_render`, batch L1b) |
| `navigation_render`  |  77 | convert           | CodeLens + definition assembly     | **generated** (`lsp_navigation_render`, batch L1b) |
| `hover_render`       | 164 | convert, context  | reverse / module / attribution md  | **generated** (`lsp_hover_render`, batch L1c) |

Read shells (filesystem):

| Module        | LOC | Internal deps                                   | Character                      | Status                                          |
| ------------- | --: | ----------------------------------------------- | ------------------------------ | ----------------------------------------------- |
| `state`       | 210 | classify, context                               | `.napl/` load family + drift   | **generated** (`lsp_state_io`, L2p1, gen #144)  |
| `diagnostics` |  69 | state, context, convert, ml, diagnostics_render | diagnostics read path          | hand-written shell (sequences reads + pure)     |
| `navigation`  | 216 | state, context, convert, navigation_render      | definition / references / lens | hand-written shell (sequences reads + pure)     |
| `hover`       | 177 | state, context, convert, ml, hover_render       | hover read path                | hand-written shell (sequences reads + pure)     |
| `backend`     | 226 | diagnostics, hover, navigation                  | `LanguageServer` impl          | hand-written (JSON-RPC surface, recorded gap)   |
| `lib` / `testkit` / `integration` | 262 | (entry / harness / corpus) | run(), fixtures, 12 tests | hand-written (entry / harness / corpus) |

L1 batch order (pure only, leaves first): (a) `convert`, `classify`; (b) `ml`,
`context`, `diagnostics_render`, `navigation_render`; (c) `hover_render`.

### L2 phase 1 — `lsp_state_io`, the read-only state shell (DONE)

`state.rs` (210 LOC) self-hosted as `lsp_state_io` (gen #144, converged on
**attempt 1 of 3**), swapped in behind the unchanged public surface, all gates
green. It is the first `napl-lsp` **shell** self-host: the generated crate owns its
own `std::fs` reads (workspace-root find, map read, attribution/ml/ir load, the
attribution-sources aggregate, mechanical/blame load, generated-context resolution,
prompt-file location read) and the YAML-to-JSON bridge, composing on the generated
pure lsp crates (`lsp_classify`, `lsp_context`) plus seven generated `napl-core`
crates (`blame`, `extensions`, `hash`, `reverse`, `schemas_map`,
`schemas_attribution`, `schemas_ir`, `schemas_ml`, `schemas_journal`). No frozen
oracle applies (fs-coupled by design); the gates are `integration.rs` 12/12
UNCHANGED, the full equivalence suite (337/0, all frozen oracles still green),
conformance 48/48 byte-identical, and `lsp_state_io`'s own 34 fs round-trip tests.

The load-bearing sequences are spec'd exactly as the pre-split code did them: the
staged classification runs `prepare` first, samples drift from disk **only** when
`Prepared::needs_drift()` and a record is present, then `finish`; `load_ml` commits
to the first readable machine-layer extension; `detect_drift` walks per-target
records in order, skipping unattributed targets, and reports the first missing or
hash-mismatched file.

**Swap = zero shell edits.** `lib.rs` replaced `mod state;` with
`pub use lsp_state_io as state;` and `napl-lsp/Cargo.toml` gained the path-dep;
`state.rs` was deleted. Because `lsp_state_io` exports state.rs's exact public
surface and returns the same generated sibling types `napl_core`/`lsp_context`
re-export, `hover.rs`, `navigation.rs`, `diagnostics.rs`, and `backend.rs` compiled
**unchanged** against `crate::state::*`.

**Adapter collapse — nothing trivial to delete.** `hover.rs` (177),
`navigation.rs` (216), and `diagnostics.rs` (69) each still sequence filesystem
reads (through `lsp_state_io`) and pure-render calls (through the generated pure
crates), so they carry real logic and **stay** hand-written; `backend.rs` (226)
dispatches into them and owns the JSON-RPC surface (recorded gap); `lib.rs` (45),
`testkit.rs` (63), and `integration.rs` (154) stay as entry/harness/corpus. Final
hand-written `napl-lsp` inventory: 950 LOC across 7 files (was 1160 across 8;
`state.rs`'s 210 LOC became the generated crate). This is what item 2 anticipated:
"a shell that still sequences reads + pure calls has real logic and STAYS."

## Fixpoint definition

The toolchain self-hosts when, for every non-escape-hatch module, stage0-generated
code passes that module's hand-written unit corpus under the shared equivalence
harness. Byte-identity is never required. The campaign is complete when the
generated toolchain can regenerate itself and still pass every corpus.

### THE FIXPOINT — REACHED (2026-07-24)

All **36 self-host modules** (23 `napl-core` + 13 `napl-cli` pure cores) were
force-regenerated from prose with the stage1 binary (coding engine: **opus**), in
dependency order; the toolchain was rebuilt from the regenerated crates (**stage2**);
and the full gate battery passed against stage2:

- Conformance **47/47 byte-identical** (goldens untouched) · Equivalence **226/226**
  · `cargo test --workspace` **245/245** · clippy **clean** · `napl status`
  **36/36 clean** · generated-workspace `cargo test` **419/419**.
- **Every module converged on code-gen attempt 1; escape-hatch list empty.**
- Every force-regen was a **byte-identical no-op** (`gen(src) == src`, verified: all
  36 journal entries recorded 0 file patches), so stage2 is bit-identical to stage1 —
  the generated source is a **literal fixed point** of the generator, stronger than
  the behavioral fixpoint the criterion requires.
- Two prompts were tightened first (step 0): `blame_render` now owns the exhaustive
  `JournalMode::Move → "move"` arm; `schemas_frontmatter` promotes the optional
  `crate:` key into the strict schema as `crate_name: Option<String>`
  (`discovery::declared_crate` now reads the strict parse). See `selfhost.md` →
  "THE FIXPOINT" for the per-module table, the shape-change-cascade finding, and the
  rust-final boundary.

Self-hosting is demonstrated end-to-end; **rust-final deletion is unblocked** (the
still-hand-written I/O shell + adapters + lsp server are catalogued in `selfhost.md`).

## Escape-hatch list

Modules that stay hand-written because current stage0 + prompt cannot reproduce
their behavior under the equivalence gate. A module leaves the list only when its
prompt drives a passing generation.

- **Generation:** _(empty)_ — no module (phase 1 or phase-2 batch 1) has failed to
  converge (28/28 generated modules on attempt 1).
- **Stage1 swap-in:** _(empty)_ — `schemas::journal` was **cleared**: the prompt now
  pins the byte-exact corrupt-line warning (`journal: skipping corrupt line {n}
(invalid JSON)`) as behavior prose + a given/expect case, the crate re-genned on
  attempt 1 to produce those bytes, and the equivalence gate now asserts the warning
  text (9/9). All 23 `napl-core` modules ship generated code with no seam left on
  the hatch.
- **Phase 2 swap-in:** _(empty)_ — batch-1's five pure cores all swapped in with
  conformance 40/40 byte-identical.
- **Fixpoint run (2026-07-24):** _(empty)_ — all 36 modules force-regenerated under
  the opus engine, every one on attempt 1, byte-identical no-ops; stage2 passed the
  full battery (conformance 47/47, equivalence 226/226). No module left stale.
- **Deps-enforcement slice (2026-07-24):** _(empty)_ — the 14 prompt-stale modules
  (9 prompt-restored + 5 kept-trimmed but never-regenned) all regenerated as clean
  no-ops (journal gens #93–#106, 0 file patches). No module left stale, no escape-hatch
  opened; `incremental` regenerated depending on its siblings.

## Deps-enforcement gate — undeclared sibling path-dep fails gen (2026-07-24)

A gen-time gate now rejects a generated module whose `Cargo.toml` `[dependencies]`
declares a **path dependency on a sibling member crate** that is not listed in the
prompt's `deps:` frontmatter (crates.io deps unpoliced; declared-but-unused allowed;
grouped/toolchain-owned crates skipped). Pure verdict = `cargo_path_dep_crates` +
`check_declared_deps` (a future `.napl` module); only the `Cargo.toml` read is I/O
shell. Conformance grew **47 → 48** (`81-gen-undeclared-dep`).

The paired hardening is a **prose-trim policy** applied to the 15 "Builds on…" prompt
sections: **WHERE a dep exists** (the "add a path dep on `../foo`, it's a workspace
sibling" enumeration) is redundant with `deps:` + the generated task text and was
trimmed; **HOW to relate to it** ("use its public API — do not reimplement its types
or logic") is spec and must stay. The campaign's honest finding: the first trim was
too aggressive on `incremental` and deleted the whole imperative, so its regen (gen
#93) **reimplemented** `LineRange`/`AttributionEntry` and dropped both sibling deps —
compiling and passing tests, a silent loss of composition. It was **reverted** to the
pre-#93 accepted state (surgically preserving the shared journal/map `#87–#92`
entries), the imperative was restored in compact form in the 9 prompts that had lost
it, and all 14 stale modules regenerated as no-ops. Detail: `selfhost.md` →
"Deps-enforcement slice".

## Layout note (RESOLVED in slice 2 — Cargo workspace)

The stage0 gen target dir is fixed at `.napl/src/rust/` per target, and generated
files are locked `0444`. The pilot put `body_lines` **at the crate root**, and
slice 1 landed later modules as **nested package crates** in subdirectories — a
layout that composed only because Cargo silently ignores a nested package from the
root, which also meant the in-gen `cargo test` gate covered only the root crate.

Slice 2 replaced this with a real **Cargo workspace**. The rust target adapter now
carries `workspace_layout = true` and an `attribution_exclude_root_files` list;
the toolchain writes and owns the workspace root `Cargo.toml` (a virtual
`[workspace]` manifest listing every member crate), refreshing it on each gen so a
new module is added as a member before its `cargo test` runs. The root manifest is
treated like the guard files (AGENTS.md/CLAUDE.md): toolchain-owned, excluded from
attribution (root-level only — per-module `Cargo.toml` files stay attributed), not
locked, not drift-checked. Every module — `body_lines` included — is now a uniform
member crate at `.napl/src/rust/<module>/`, and the in-gen `cargo test` runs at the
workspace root, covering **all 13 members** in one gate. The shared equivalence
harness (`selfhost/equivalence/`) remains the behavioral cross-module gate.

## Shell wave — self-hosting the `napl-cli` I/O surface (OPEN)

Phases 1–2 (batches 1–3) extracted every cleanly-separable **pure core** out of
`napl-cli` and generated it, keeping the surrounding I/O shell hand-written. The
**shell wave** goes the rest of the way: it self-hosts the _shells themselves_ —
the filesystem, subprocess, and orchestration plumbing — so that ultimately every
hand-written `.rs` body under `rust/crates/napl-cli` (and then `napl-lsp`) can be
deleted (the **rust-final** endgame). A shell module does I/O, so its given/expect
equivalence corpus is thin or empty; the **gate is the 48-scenario conformance
corpus** (byte-identical goldens), which is the sole spec of observable CLI
behavior. A pure straggler that still has a unit corpus is gated the phase-1 way
(equivalence harness); a shell is gated by conformance byte-identity before and
after each swap.

### Remaining hand-written `napl-cli` inventory (LOC from `wc -l`, 2026-07-24)

Class: **(a)** pure-decision residue that slipped through (immediate prompt
candidate _with_ a unit corpus, gated by the equivalence harness); **(b)** thin
I/O shell whose behavior the conformance corpus fully pins (prompt candidate gated
by corpus); **(c)** architectural glue (arg-parse / error plumbing / binary entry)
that collapses **last**.

| Module          |  LOC | Already-swapped pure core         | Residual hand-written surface                                                                                                                                                                    | Class                                                     | Conformance pin                                                          |
| --------------- | ---: | --------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------- | ------------------------------------------------------------------------ |
| `cmd_build`     |   12 | —                                 | prints the deprecation notice, returns 0                                                                                                                                                         | **(b)** thinnest shell                                    | `04-build-deprecated`                                                    |
| `cmd_test`      |   30 | —                                 | `get_adapter`+`resolve_paths`+`create_dir`+`run_command`+print                                                                                                                                   | (b) shell (needs `process`)                               | `51-test-passthrough`                                                    |
| `cmd_status`    |   35 | —                                 | orchestration: map/journal read → heal → aliases → find prompts → dup-check → classify → print                                                                                                   | (b) orchestration shell                                   | `20`–`24`,`76`                                                           |
| `error`         |   35 | —                                 | `CliError` type + `From<SchemaError>`/`From<io::Error>`                                                                                                                                          | **(c)** glue                                              | all (stderr `napl: {msg}`)                                               |
| `clock`         |   47 | `clock_fmt`                       | `now()` reads `NAPL_FIXED_NOW`/wall clock                                                                                                                                                        | (b)/(c) tiny env shell                                    | fixed-now branch only (**gap:** wall-clock branch untestable)            |
| `discovery`     |   69 | —                                 | `declared_crate` (**pure**), `check_duplicate_modules` (dup-detect verdict is **pure**; fs-read is shell), `module_paths` (**pure** mapping; fs-read is shell)                                   | **(a)** pure stragglers in a (b) fs shell                 | `27-duplicate-module`                                                    |
| `fsutil`        |   70 | —                                 | `read_opt`/`write`/`set_mode`/`exists`/`mkdir_parent` + mode consts (all fs I/O over `std`)                                                                                                      | **(b)** thinnest I/O shell (leaf)                         | transitively every fs scenario (**no isolated pin**)                     |
| `paths`         |   83 | `paths_core`                      | `find_prompt_files`/`walk` (readdir + alias filter)                                                                                                                                              | (b) fs-walk shell                                         | `40`,`41` (alias discovery), all                                         |
| `state`         |   89 | schema cores                      | `read_map`/`write_map`/`read_journal`/`append_journal_entry`/`read_lock`/`write_lock` (fs over generated parsers); `default_lock` is (c) schema glue                                             | (b) fs state shell                                        | `25` (lock contention), all gen                                          |
| `driftdetect`   |  143 | `driftdetect_replay`              | `classify_file`/`detect_gen_drift` (fs read + hash)                                                                                                                                              | (b) fs classifier shell                                   | `23`,`60`,`61`                                                           |
| `snapshot`      |  154 | `snapshot_diff`,`snapshot_filter` | `walk`/`snapshot_hashes`/`snapshot_contents` (readdir + hash)                                                                                                                                    | (b) fs-walk shell                                         | via drift/heal scenarios                                                 |
| `cmd_init`      |  162 | —                                 | scaffold: writes `.napl/` tree, `lock.json`, example prompt, guard files, hook (composes on generated `guard`/`targets`)                                                                         | (b) scaffold-I/O shell                                    | `01`,`02`,`62`,`63`                                                      |
| `statusclass`   |  168 | `statusclass_render`              | `classify_prompt`/`detect_drift` (fs read + hash + scan)                                                                                                                                         | (b) fs classifier shell                                   | `20`–`24`,`76`                                                           |
| `main`          |  186 | —                                 | clap parse + `--version` + dispatch + top-level `napl: {err}`                                                                                                                                    | **(c)** binary entry glue                                 | `03-version`, all (dispatch/exit codes)                                  |
| `cmd_watch`     |  191 | `watch_filter`                    | `notify` watcher loop + debounce + gen dispatch                                                                                                                                                  | (b) shell — **external `notify` crate + threads**         | `80-watch-once` only (**gap:** live loop uncovered; likely escape-hatch) |
| `cmd_blame`     |  208 | `blame_render`                    | journal read + `blame_file` compute + print                                                                                                                                                      | (b) blame-I/O shell                                       | `30`–`33`                                                                |
| `healing`       |  262 | `healing_core`, `healing_io`      | **swapped** (batch 4): thin adapter over the generated verdict + shell crates                                                                                                                    | **(a)** pure decision + **(b)** fs shell                  | `28`,`29`,`35`                                                           |
| `cmd_reconcile` |  280 | `reconcile_derive`                | drift-detect + agent run + journal/map writes                                                                                                                                                    | (b) reconcile orchestration shell                         | `72`,`73`                                                                |
| `process`       |  435 | —                                 | `run_command` (subprocess spawn + capture), gen lockfile (`flock`) — all over `std::process`, leaf                                                                                               | **(b)** subprocess/lock shell (leaf)                      | `25` (contention), all gen/test (spawn)                                  |
| `cmd_gen`       | 1483 | 4 gen\_\* cores                   | `run_gen_locked` orchestrator + `run_attempts`/`retry_for_change`/`derive_*` LLM loops + fs/journal/manifest writes; `check_declared_deps` deps-gate verdict is **pure** (flagged future module) | (b) irreducible I/O shell + **(a)** `check_declared_deps` | all gen scenarios; `81-gen-undeclared-dep`                               |

### Linking architecture — least-glue integration of generated shell crates

Evidence from the existing seams (`napl-cli/Cargo.toml` lines 23–35 path-dep every
generated cli crate; `clock.rs`/`state.rs`/etc. re-export them behind unchanged
module call sites; `napl-core`'s stage1 swap preserved its public surface so
`napl-cli`/`napl-lsp` needed **zero edits**). The shell wave extends that exact
pattern:

1. **Generated crate = the I/O entry function.** A shell module's generated crate
   exposes the operation it performs (`read_opt(&Path) -> io::Result<Option<String>>`,
   `run() -> i32`, `run_command(cmd, args, cwd) -> RunOutput`, …). It does its **own**
   I/O with `std::fs`/`std::process` — the rust target idiom ("a Rust library crate,
   modern idiomatic Rust") does not forbid `std`; only the _agent's_ tools are scoped
   to `cargo`/`rustc`/`rustfmt`. It path-deps generated siblings for any composition
   and **never** a hand-written crate.
2. **Hand-written module becomes a thin re-export/wrap adapter.** `mod fsutil { pub
use fsutil_io::*; }`; `pub fn run() -> CliResult<i32> { Ok(build_notice::run()) }`.
   Call sites and `main.rs` are unchanged — the same "preserve the public surface"
   discipline that made the stage1 core a zero-edit swap.
3. **Keep hand-written types out of generated crates (the boundary rule).** Prefer
   crates that return **`std` types** (`io::Result`, `String`, `i32` exit codes) so
   nothing hand-written crosses the seam. Where a command must yield `CliError`, the
   generated crate surfaces a **generated-local error** (or a plain message string)
   and the adapter `map_err`s it to `CliError` — the identical seam the schema
   adapters use. `CliError`/`CliResult` themselves are **category (c)** and stay in
   the shrinking `error.rs` until the glue-collapse.
4. **`main.rs` is the final glue-collapse target.** As each `cmd_*` becomes a
   generated crate, `main.rs` shrinks to clap parsing + dispatch. It collapses last:
   once every command is a generated crate, `main.rs` can dispatch to them directly
   and the re-export adapters + `error.rs` are deleted together. The binary entry
   (`fn main` / `real_main`) is the irreducible hand-written seam — the CLI analog of
   `cmd_gen`'s I/O skeleton.

### Dependency-safe, corpus-gated batch order

Each batch keeps conformance **48/48 byte-identical** before and after every swap;
a golden change = revert and investigate.

- **Batch 1 (this run) — leaves + pure stragglers.** `fsutil_io` (fs primitives,
  leaf, clean `std::io` boundary), `build_notice` (`cmd_build`, leaf, `i32`/`String`
  boundary), `discovery_core` (the pure `declared_crate`/dup-detect-verdict/
  `module_paths` stragglers → `schemas_frontmatter`). Pins: broad fs coverage +
  `04` + `27`.
- **Batch 2 (DONE) — the subprocess/state leaves.** `process_run` (subprocess spawn +
  capture + gen lockfile, leaf) and `state_io` (fs map/journal/lock over generated
  schema parsers + `fsutil_io`). Unblocks `cmd_test`. Pins: `25`, `51`, all gen.
- **Batch 3 — the fs-walk / classifier shells.** `paths_walk` (`find_prompt_files`),
  `snapshot_io` (walk/hashes/contents), `statusclass_io` (`classify_prompt`/
  `detect_drift`), `driftdetect_io` (`classify_file`/`detect_gen_drift`), `healing_io`
  (`heal_moved_files` — extract the pure LCS verdict first). Compose on generated
  pure cores + `hash` + `fsutil_io`. Pins: `20`–`24`, `28`–`29`, `35`, `76`.
- **Batch 4 — the command shells.** `cmd_init_io`, `cmd_status_io`, `cmd_test_io`,
  `cmd_blame_io`, `cmd_reconcile_io`, and `cmd_watch_io` (**escape-hatch risk:** the
  live `notify` event loop is external-crate + thread I/O and only `80-watch-once`
  pins any of it). Pins: `01`–`02`,`62`–`63`; `20`–`24`; `51`; `30`–`33`; `72`–`73`;
  `80`.
- **Batch 5 — the `cmd_gen` fixpoint.** Generate `check_declared_deps` (pure) and
  shrink the residual `run_gen_locked`/`run_attempts`/`derive_*` I/O skeleton as far
  as it composes; the LLM-loop orchestrator is the irreducible shell. Pins: all gen,
  `81`.
- **Glue-collapse (final) — `main` + `error` + `clock::now`.** Category (c). Dispatch
  `main.rs` directly to the generated command crates; delete the re-export adapters
  and `error.rs` seam. The binary entry stays hand-written by design.

### Scenario-coverage gaps to flag (do **not** add scenarios speculatively)

- **`fsutil_io`** has no isolated scenario — it is exercised transitively by every
  fs-touching scenario, which is sufficient as a gate but leaves no single pin.
- **`cmd_watch`** live loop: only the `--once` path (`80`) is pinned; the debounce +
  `notify` event stream is uncovered and depends on an external crate + threads. It
  did **not** escape-hatch: batch 5 captured the debounce loop as spec inside
  `cmd_watch_io` behind an injected `poll_event`/`running`/`run_gen` seam, leaving only
  the `notify`/`ctrlc` wiring hand-written.
- **`clock::now()`** wall-clock branch is inherently untestable (only the
  `NAPL_FIXED_NOW` branch is exercised); `now()` stays a hand-written env-read seam.
- **`process`** kill/timeout paths beyond lockfile contention (`25`) and normal
  spawn (gen/test scenarios) are thinly pinned — flag before self-hosting `process`.

### Batch 1 — results (DONE)

Three modules, each `napl gen rust --module <m>` from `selfhost/cli/`, each
**converged on attempt 1 of 3**, swapped in behind unchanged call sites,
conformance **48/48 byte-identical** after each swap. Totals: **39/39 generated
modules**, escape-hatch list still empty.

| Generated crate  | Replaces (napl-cli surface)                                             | Class                | Deps                  | Gate                                     |
| ---------------- | ----------------------------------------------------------------------- | -------------------- | --------------------- | ---------------------------------------- |
| `fsutil_io`      | `fsutil::{read_opt,mkdir_parent,write,set_mode,exists,*_MODE}`          | (b) I/O shell (leaf) | —                     | conformance (fs) + crate temp-file tests |
| `build_notice`   | `cmd_build::run` (the deprecation notice + exit 0)                      | (b) thinnest shell   | —                     | `04` + equivalence `notice()`            |
| `discovery_core` | `discovery::{declared_crate, find_duplicate_module, module_paths_from}` | (a) pure stragglers  | `schemas_frontmatter` | `27` + equivalence                       |

The first **shell** self-hosts of the campaign. `fsutil_io` proves the linking
architecture's boundary rule end-to-end: the generated crate does its own
`std::fs`/unix-mode I/O and returns `std::io::Result`/`bool`/`u32`, so the swap is
a bare `pub use fsutil_io::*;` re-export with **no hand-written type crossing the
seam** (its two temp-file round-trip tests ride along as the regression net).
`build_notice` proves the command-entry pattern: the generated crate owns the
`println!` and returns an `i32` exit code, and the `cmd_build` shell is a one-line
`Ok(build_notice::run())` adapter with `main.rs` unchanged; its `notice()` string
is byte-pinned in the equivalence harness and `04-build-deprecated` pins the I/O.
`discovery_core` is the pure-straggler representative: an extraction refactor moved
the fs reads into the `discovery` shell (which now builds `(raw, rel)` pairs) and
the three pure decisions — `declared_crate`, the byte-exact duplicate-module verdict
(`27`), and the `module -> path` index — became a generated crate composing on
`schemas_frontmatter`, the public signatures unchanged so `cmd_status`/
`cmd_reconcile`/`cmd_gen` call sites are untouched.

**Gate numbers (post-batch-1):** conformance **48/48 byte-identical** · equivalence
**231/231** (226 + `build_notice` 1 + `discovery_core` 4) · `cargo test --workspace`
**247/247** (181 napl-core + 45 napl-cli + 16 napl-lsp + 5 cross_check) · clippy
**clean** · `napl status` (selfhost) **39/39 clean** · generated tree drift-clean.

**Boundary confirmed for the wave:** none of the three pulled `CliError`/`CliResult`
into a generated crate — `fsutil_io` returns `std::io::Result`, `build_notice`
returns `i32`, `discovery_core` returns `Option<String>`/`BTreeMap`, and each
adapter maps to the caller's expected shape (or is a bare re-export). This validates
the linking-architecture boundary rule: keep the hand-written `error` glue on the
shell side, generated crates speak `std` types.

### Batch 2 — results (DONE)

Two modules, each `napl gen rust --module <m>` from `selfhost/cli/`, each
**converged on attempt 1 of 3**, swapped in behind unchanged call sites,
conformance **48/48 byte-identical** after each swap. Totals: **41/41 generated
modules**, escape-hatch list still empty.

| Generated crate | Replaces (napl-cli surface)                                                                                                                  | Class                            | Deps                                                                        | Gate                                                      |
| --------------- | -------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------- | --------------------------------------------------------------------------- | --------------------------------------------------------- |
| `process_run`   | `process::{run_command, run_agent, run_codex, run_custom, llm_complete, program_available, GenLock, RunOutput, is_alive, acquire_gen_lock*}` | (b) subprocess/lock shell (leaf) | —                                                                           | `25` + `51` + all gen/spawn + crate lock round-trip tests |
| `state_io`      | `state::{read_map, write_map, read_journal, append_journal_entry, read_lock, write_lock, default_lock, load_prompt_aliases}`                 | (b) fs state shell               | `fsutil_io`, `schemas_map`, `schemas_lock`, `schemas_journal`, `extensions` | `25` + all gen + crate fs round-trip tests                |

`process_run` is the first **subprocess** self-host: the generated crate owns all
`std::process` spawning (coding-agent runners, the LLM client, the test-command
runner, the `--version` availability probe, the `kill -0` liveness probe) and the
exclusive-create gen lockfile, returning `std` types (`RunOutput`, `bool`,
`GenLock`) or a plain message `String` for the error-carrying operations. The
error strings — the spawn-failure messages and the byte-exact lock-contention
message (`another napl gen is already running (pid {held}); the lock {path} is
held. …`, pinned by `25`) — are produced in the generated crate and the
`process.rs` shell wraps them with `.map_err(CliError::new)`. The schema-coupled
engine dispatch (`AgentEngine`/`resolve_engine(&AgentConfig)`/`require_engine`/
`run_coding_agent`) stays hand-written in the shell, calling the generated
primitives — the boundary rule again: no schema/`CliError` type crosses into the
generated leaf, which stays `deps: []`. The four lock round-trip tests ride along
in **both** the generated crate (its behavioral corpus) and the shell (a
regression net over the wrappers). Two seam notes: the generated `GenLock` does not
derive `Debug` (not a behavior), so the shell's contention test matches on the
`Err` instead of `unwrap_err()`; and routing the shell's `acquire_gen_lock`
through its own `acquire_gen_lock_with(.., &process_run::is_alive)` keeps that
wrapper live (no dead-code).

`state_io` is the first generated crate to **compose on another generated cli
crate** (`fsutil_io`) alongside four generated `napl-core` schema crates. It reads
and writes the map, journal, and lock, doing the filesystem I/O over the generated
parsers/serializers (`schemas_map::{parse_map, map_to_json, empty_map}`,
`schemas_lock::parse_lock`, `schemas_journal::read_journal_str`,
`extensions::default_prompt_aliases`). The error-byte contract is the load-bearing
part: the generated crate returns the **bare underlying message** as a `String`
(the parser's error, the I/O error's `to_string`, or the one hard-coded `missing
.napl/lock.json — run 'napl init' first`), which is exactly what the shell's
`From<SchemaError>`/`From<io::Error>` glue already produced — so the `state.rs`
shell wraps each with `.map_err(CliError::new)` and the bytes are identical. The
returned schema types (`NaplMap`/`HlLock`/`JournalEntry`) are the same generated
types `napl_core::schemas` re-exports, so they unify and the shell's callers are
untouched (`default_lock` is a bare re-export). Swapping it also removed the now-
unused `fsutil::mkdir_parent` re-export from the batch-1 `fsutil` adapter (neither
`process` nor `state` calls it anymore).

**Gate numbers (post-batch-2):** conformance **48/48 byte-identical** · equivalence
**231/231** (unchanged — both batch-2 modules are I/O shells with no pure
equivalence surface; their corpus is the crates' own fs/lock round-trip tests) ·
`cargo test --workspace` **247/247** (181 napl-core + 45 napl-cli + 16 napl-lsp + 5
cross_check) · clippy **clean** · `napl status` (selfhost) **41/41 clean** ·
generated tree drift-clean.

### Batch 3 — results (4 of 5 DONE; `healing_io` deferred, landed in batch 4)

Four of the five planned fs-walk / classifier shells self-hosted, each swapped in
behind unchanged call sites, conformance **48/48 byte-identical** after each swap.
Totals: **45/45 generated modules**, escape-hatch list still empty. `healing_io`
(the `heal_moved_files` LCS-verdict shell) was deferred here for a structural split
decision (extract the pure LCS verdict crate first) and landed in **batch 4** below.

| Generated crate  | Replaces (napl-cli surface)                                                              | Class               | Deps                                                                | Gate                                            |
| ---------------- | --------------------------------------------------------------------------------------- | ------------------- | ------------------------------------------------------------------- | ----------------------------------------------- |
| `paths_walk`     | `paths::find_prompt_files`                                                               | (b) fs-walk shell   | `extensions`                                                        | broad discovery + crate walk test               |
| `snapshot_io`    | `snapshot::{snapshot_hashes, snapshot_contents}`                                        | (b) fs-walk shell   | `hash`, `snapshot_filter`                                          | `20`–`24`, `76` + crate fs tests                |
| `statusclass_io` | `statusclass::classify`                                                                  | (b) classifier shell| `hash`, `schemas_map`, `statusclass_render`                        | `20`–`24` + crate fs tests                      |
| `driftdetect_io` | `driftdetect::{classify_file (internal), detect_gen_drift}`                              | (b) fs-drift shell  | `drift`, `driftdetect_replay`, `hash`, `schemas_journal`, `schemas_map`, `text_diff` | `23`, `28`–`29`, `35`, `60`–`61`, `72` + crate tests |

`paths_walk` owns the prompt-file discovery walk (`IGNORED_DIRS`
`node_modules`/`.napl`/`.git`, missing dir → empty, sorted), converting the shell's
`&[String]` extension list to the `Option<&[&str]>` its `extensions::is_prompt_file`
dep expects; the `paths.rs` shell is a bare `pub use paths_core::{rel_to,
resolve_paths, NaplPaths}; pub use paths_walk::find_prompt_files;`. `snapshot_io`
walks a tree into an ordered `BTreeMap` of hashes or contents behind a
`SnapshotFilter`, any `read_dir` error mapping to an empty snapshot; the shell wraps
its `Result<_, String>` with `.map_err(CliError::new)` and keeps re-exporting the
pure `snapshot_diff`/`snapshot_filter`. `statusclass_io` classifies one prompt's
status (drift → unattributed → never-generated → prompt-stale → clean, in that
order) with the **frontmatter parse deliberately kept in the shell** (so the bridged
`FrontmatterError` bytes are preserved) — the shell passes the already-parsed
`module` + `targets` in and only I/O read errors cross as `String`. `driftdetect_io`
owns the generation-drift walk: it reconstructs each attributed file's journal
baseline, reads the current file off disk, and reports `Edited`/`Missing` drift as
`Vec<ModuleDrift>`; the private `classify_file` moved into the generated crate and
the `driftdetect.rs` shell shrank to a `detect_gen_drift` wrapper
(`.map_err(CliError::new)`) plus the still-needed `pub use
driftdetect_replay::reconstruct_file_content` re-export (consumed by `healing`). The
returned `ModuleDrift`/`JournalEntry`/`NaplMap` are the same generated types
`napl_core` re-exports, so `cmd_gen`/`cmd_reconcile` call sites are untouched.

**Gate numbers (post-batch-3, 4 modules):** conformance **48/48 byte-identical** ·
equivalence **231/231** (unchanged — all four are I/O shells with no pure
equivalence surface) · `cargo test --workspace` **247/247** · clippy **clean** ·
`napl status` (selfhost) **45/45 clean** · generated tree drift-clean.

### Batch 4 — results (healing, the LCS move-match shell)

`healing.rs` (262 LOC) self-hosted as **two** modules by a decided split: a pure
verdict crate and the fs/journal shell composing it, each converged on **attempt 1
of 3**, swapped in behind the unchanged public surface, conformance **48/48
byte-identical** after the swap. Totals: **47/47 generated modules**, escape-hatch
list still empty.

| Generated crate | Replaces (napl-cli surface)                                       | Class                 | Deps                                                                                                                                        | Gate                                              |
| --------------- | ----------------------------------------------------------------- | --------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------- |
| `healing_core`  | the pure move-match verdict (`lcs_len` + clean/drifted/ambiguous) | (a) pure decision     | `text_diff`                                                                                                                                 | `28`,`29`,`35` + equivalence 8/8                  |
| `healing_io`    | `healing::heal_moved_files`                                        | (b) fs/journal shell  | `healing_core`, `hash`, `schemas_journal`, `schemas_map`, `targets`, `snapshot_io`, `snapshot_filter`, `driftdetect_replay`, `fsutil_io`, `paths_core`, `state_io` | `28`,`29`,`35` + crate fs round-trip tests        |

`healing_core` is the pure straggler the wave kept flagging: `lcs_len` and
`move_verdict(old_path, target, old_hash, baseline, candidates, claimed)` decide a
lost file's fate (`Clean`/`Drifted`/`NoMatch`/`Ambiguous`) with the two ambiguity
messages owned byte-exactly (scenario `35` pins the identical-content form). It
depends only on `text_diff::to_lines`, the byte-exact line split the 50-percent
similarity threshold needs, rather than reimplementing it. Its eight-case
equivalence corpus (byte-exact verdicts vs the hand-written `healing.rs`) is the
first pure-verdict corpus of the shell wave. `healing_io` owns the walk and the
write: it finds the tracked files missing from disk, collects the untracked
candidate pool per target (adapter exclusions via `snapshot_filter` + `snapshot_io`),
reconstructs each lost file's baseline (`driftdetect_replay`), asks `healing_core`
for the verdict, then rewrites the map and appends one `move` journal entry per heal
(`state_io`), relocking a clean move at its new path (`fsutil_io`). The clock seam
crosses as an injected `now: &dyn Fn() -> String` (the `process_run` precedent), so
no hand-written type enters the generated crate; the `healing.rs` shell is a thin
`map_err(CliError::new)` wrapper passing `&crate::clock::now`, and dropping its old
`crate::driftdetect::reconstruct_file_content` consumer let the `driftdetect.rs`
re-export move into that module's tests.

**Gate numbers (post-batch-4):** conformance **48/48 byte-identical** (heal
scenarios `28`/`29`/`35` byte-identical) · equivalence **239/239** (231 + `healing_core`
8) · `cargo test --workspace` **247/247** · clippy **clean** · `napl status`
(selfhost) **47/47 clean** · generated-tree `cargo test` all-ok (`healing_core` 19,
`healing_io` 10) · both crates locked `0444`.

### Batch 5 — results (the command shells)

Every `napl` subcommand shell self-hosted as a generated `cmd_*_io` crate, each
converged on **attempt 1 of 3**, swapped in behind the unchanged `main.rs` dispatch
and the unchanged `*Args` structs, conformance **48/48 byte-identical** after every
swap. Totals: **53/53 generated modules**, escape-hatch list still empty (`cmd_watch`
did **not** escape-hatch: the live loop is captured behind injected seams, below).

| Generated crate    | Replaces (napl-cli surface) | Gen | Seams injected by the shell                              | Pins                     |
| ------------------ | --------------------------- | --- | ------------------------------------------------------- | ------------------------ |
| `cmd_test_io`      | `cmd_test::run`             | 124 | none                                                    | test-passthrough         |
| `cmd_init_io`      | `cmd_init::run`             | 125 | none                                                    | `01`,`02`,`62`,`63`      |
| `cmd_blame_io`     | `cmd_blame::run`            | 126 | none                                                    | `30`–`33`                |
| `cmd_status_io`    | `cmd_status::run`           | 127 | `now` clock                                             | `20`–`24`                |
| `cmd_reconcile_io` | `cmd_reconcile::run`        | 128 | `run_agent` closure + `now` clock                       | `72`,`73`                |
| `cmd_watch_io`     | `cmd_watch::{run_once, run_loop}` | 129 | `run_gen` + `poll_event` (`WatchPoll`) + `running` | `80-watch-once`          |

`cmd_reconcile_io` is the fattest: it owns the whole detect-amend-accept flow
(drift detection, gen-lock acquisition, the per-drift loop, the map and journal
writes, every printed line), composing on `driftdetect_io`, `reconcile_derive`,
`state_io`, `prompts`, `incremental`, `text_diff`, `hash`, and `fsutil_io`. The two
behaviors it cannot reach cross as injected `&dyn Fn` refs (the `process_run` /
`healing_io` precedent): the coding-agent run (`run_agent: &dyn Fn(&str) ->
Result<(), String>`) and the clock (`now`). All agent-engine dispatch — the lock
backend check, `get_adapter`, `resolve_engine`, `require_engine`, the model and
agent-tools — stays in the `cmd_reconcile.rs` shell, which resolves it once and folds
`run_coding_agent` into the injected closure. The `parse_frontmatter` error bridge
(the four-variant byte-exact contract) is reproduced in-crate, as in `cmd_status_io`.

`cmd_watch_io` captures the full debounce loop as spec, not just the deterministic
`--once` path. Because a generated crate takes no external dependency and cannot call
the hand-written `cmd_gen`, three behaviors cross as injected refs: the gen dispatch
(`run_gen: &dyn Fn(Option<&str>) -> Result<i32, String>`), the raw filesystem-event
source (`poll_event: &dyn Fn(u64) -> WatchPoll`, whose `WatchPoll` is `Event(Vec<
PathBuf>)` / `Idle` / `Closed`), and the stop signal (`running: &dyn Fn() -> bool`).
The generated `run_loop` owns the announce line, the 200 ms responsiveness tick, the
debounce drain, the ignored-path filter (`watch_filter` + `extensions`), the
`change  {rel}` reporting, the frontmatter-to-module collection, the scope filter,
and the per-module dispatch. The `cmd_watch.rs` shell shrinks to the `notify` watcher
setup, the `ctrlc` handler, and the three closures. This is what leaves the shell wave
with an empty escape-hatch list.

**Gate numbers (post-batch-5):** conformance **48/48 byte-identical** (incl
`reconcile-nothing` and `80-watch-once`) · equivalence **239/239** (unchanged — the six
command crates are I/O shells with no pure equivalence surface) · `cargo test
--workspace` **247/247** · clippy **clean** · `napl status` (selfhost) **53/53 clean** ·
generated-tree `cargo test` all-ok (`cmd_reconcile_io` 13, `cmd_watch_io` 15) · every
crate locked `0444`.

## rust-final: the mechanical removal (closing state)

This is the endgame of the shell wave. With the full fixpoint held (gens #146 to
#207, **62/62 zero-patch no-ops**: every self-host module force-regenerated through
the shipping binary reproduced its own source byte-for-byte), every hand-written
`.rs` body that merely duplicated a generated crate was deleted, leaving only the
permanent glue the generated crates require. The tag `rust-final` (at `e43500c`)
marks the final mixed tree (generated crates shipping, residual duplicates still
present); the removal is a single commit on top of it, and reverting that one
commit restores the pre-deletion build.

### The removal commit

The mechanical removal (`6cc9849`) deletes **twenty** hand-written files that
duplicate a generated module and applies **only** the retargeting those deletions
force: **1,612 lines removed** against 27 lines of forced rewiring, all in one
commit.

- **napl-core re-export shims (12):** `blame`, `body_lines`, `drift`, `guard`,
  `hash`, `incremental`, `parse_output`, `prompts`, `reverse`, `targets`,
  `text_diff`, `yaml`. Each was a `pub use gen_X::{...}` file plus its regression
  corpus; `lib.rs` now aliases the generated crate directly (`pub use gen_X as X`),
  keeping `prompts` and `yaml` as selective inline lists so the exported name set
  stays byte-identical to the tag.
- **schemas re-export shims (3):** `journal`, `line_range`, `ordered_map` (pure
  `pub use schemas_X::{...}`, no error bridge); `schemas/mod.rs` retargets them to
  the generated crates.
- **napl-cli shims and test-corpus files (5):** `fsutil`, `driftdetect`,
  `snapshot`, `statusclass` (pure test-corpus, not on the dispatch path) and `paths`
  (`pub use paths_core::resolve_paths`); `cmd_gen.rs`/`cmd_reconcile.rs` now
  `use paths_core::resolve_paths` directly and `napl-cli/Cargo.toml` drops the nine
  deps used only by the deleted files.

The 116 in-file tests the deleted shims carried are not lost: they live on in the
shared equivalence harness (`selfhost/equivalence/`), which remains the behavioral
cross-module gate. Gate battery from the post-removal release binary: conformance
**48/48 byte-identical** · `cargo test --workspace` **126/0** · clippy **clean** ·
equivalence **337/0** · `napl status` (selfhost) **62 clean**, escape-hatch list
**empty** · `napl-wasm` wasm32 build green · generated crates locked `0444`.

### The permanent-glue inventory (as reality proved it)

The checklist's responsibility-based inventory held, with the survey corrections a
full-tree read surfaced. What stays hand-written, by responsibility:

- **Binary entry and dispatch:** `napl-cli/src/main.rs` (clap schema, `--version`,
  cwd resolution, dispatch) and `cmd_build.rs` (the deprecation notice).
- **Error bridging:** `error.rs` (`CliError`/`CliResult` mapping at every
  generated-crate seam).
- **Clock:** `clock.rs` (`now()` wall-clock / `NAPL_FIXED_NOW` read; the corpus gap
  documented earlier).
- **napl-cli I/O seam shells (survey correction to the checklist's named subset):**
  `cmd_gen.rs`, `cmd_reconcile.rs`, `cmd_watch.rs`, `process.rs`, `state.rs`. These
  are the CLI analog of the LSP read shells: they sequence I/O, dispatch, the OS
  watcher, and inject the seams the pure generated crates require. They are clearly
  glue by the same sequence-and-inject responsibility, so they are kept, not
  deleted; the checklist's named list (`main`/`cmd_build`/`error`/`clock`) was a
  subset of the real napl-cli glue.
- **napl-core facades and bridges:** `lib.rs` (the public module surface, retargeted
  to `pub use gen_X as X`), `schemas/mod.rs` (the schemas facade plus `SchemaError`),
  and `extensions.rs` (the `Vec<String>` versus `&str` type-seam bridge).
- **schemas bridging submodules:** `frontmatter.rs`, `ir.rs`, `map.rs`, `lock.rs`,
  `ml.rs`, `attribution.rs`, each of which maps a generated error enum onto
  `SchemaError` and/or normalizes `LineRange`. These are permanent glue beyond the
  singly-named `schemas/mod.rs` facade.
- **scanner.rs, the rename bridge (reclassified, caught at first build):**
  `pub use gen_scanner::{... scan as scan_document ...}`. The generated crate names
  the entry `scan`; consumers (`hover`, `navigation`, wasm) expect `scan_document`.
  A whole-crate alias cannot carry the rename, so `scanner.rs` stays as the exact
  tagged bridge file, the same class as `extensions.rs`. It was the only rename among
  the shims, which is why the final delete set is twenty, not twenty-one.
- **napl-lsp glue shells (already final before rust-final):** `backend.rs`, `lib.rs`,
  `hover.rs`, `navigation.rs`, `diagnostics.rs`. Each still sequences reads and
  pure-render calls, so it carries real logic and stays.
- **Test-only surfaces:** `napl-core/tests/cross_check.rs` (the TS-fixture
  cross-check, driven through the facade), `napl-lsp/src/integration.rs`,
  `napl-lsp/src/testkit.rs`, and `napl-lsp/tests/never_writes_state.rs`.
- **Build wiring:** all `Cargo.toml` manifests, workspace membership, lockfiles.

### Backlog surfaced (not acted on)

`napl-cli/Cargo.toml` carries two path-deps unused by any `napl-cli` source file:
`discovery_core` and `healing_io`. Both are **pre-existing at the `rust-final` tag**
(not caused by the removal) and were left untouched under the removal's
nothing-else-may-change rule; they are noted here as backlog.

### Loop proof (gen #208)

The removal is proven live, not just by rebuild. `napl gen rust --module cmd_gen_io
--force` was run through the **post-removal** release binary (`71d6d63`). The
dependency-rich orchestrator module ran the full agent loop (generated tests, the
IR/attribution/ML derivations) and produced **zero source patches** with an honest
journal/map entry (gen #208), `napl status` clean before and after. The generated
source is a literal fixed point of the generator built from the reduced tree.

### Hand-written LOC after removal

The residual hand-written surface is the glue inventory above and nothing else:
**3,933 LOC across 28 files**, split `napl-core` **1,380** (facades, the schema
error/type bridges, `scanner`, `cross_check`), `napl-cli` **970** (entry, error,
clock, and the five I/O seam shells, `cmd_gen.rs` now a 207-LOC shell), and
`napl-lsp` **1,583** (the JSON-RPC server shells plus harness and corpus). Every
other `.rs` body that once lived under `rust/crates/` is now a generated crate under
`selfhost/.napl/src/rust/`, consumed by path. This closing state supersedes the
earlier "thin adapter" descriptions in the Stage1 and shell-wave sections above:
the pure re-export adapter files are gone, and `lib.rs` / `schemas/mod.rs` now alias
the generated crates directly.
