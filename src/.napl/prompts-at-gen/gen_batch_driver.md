# Batch gen wave driver: the sweep orchestrator over the pure planner

This module is the wave driver of the NAPL changeset compiler: the orchestration
decision core that turns one no-argument `napl gen` into a whole-changeset sweep. When
a user edits any number of prompts across any number of modules and runs `napl gen`
with no module scope, the command must discover which modules went stale, order them so
dependents follow their dependencies, group them into concurrency waves whose members
never contend, run those waves one module at a time in the pinned reference schedule,
halt only the dependents of a module whose gen did not land, refill the derivation
documents a prior run left empty or absent, and print one per-module verdict report for
the whole sweep. This module owns the decisions in that sentence. It does not own the
planning arithmetic and it does not own the commit.

## What this module is and is not

The planning arithmetic already exists and this module never reimplements it. The pure
planner `gen_batch_core` owns the stale set, the conflict-domain assignment, the ordered
waves, the halted closure, and the per-module verdict skeleton. This driver reaches those
decisions by calling `gen_batch_core`'s public functions, never by recomputing scheduling,
domain grouping, or halting logic of its own. If a behavior below restates a planner rule,
it restates it to make the interaction observable, not to invite a second implementation.

The per-module commit already exists and this driver never performs it. Each module's gen
is a full store transaction owned by the per-module gen path (its stage, publish, commit,
and install, with ordinals allocated inside the commit critical section of the store and
events minted there). This driver delegates every module's commit to that path through an
injected runner and never allocates an ordinal, never mints an event, and never writes a
store object itself. It decides which module the runner is asked to gen, in what order,
and how to describe the outcome the runner reports back.

So this driver is a pure decision core with two injected seams: the per-module runner that
performs a module's gen, and the gathered per-module facts the driver reasons over. It
touches no filesystem, no clock, and no source of randomness of its own. Every rule below
is total and deterministic, so every rule is a conformance-pinned function, not a described
intention. The thin binding shell that supplies the real runner (the store-backed per-module
gen path), gathers the real facts from the store, mints the sweep identity, and may run a
wave's disjoint-domain members concurrently is a sanctioned hand-written seam outside this
crate, exactly as `store_io` is the shell for the pure `store_txn_core`.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned by the
toolchain, leave it alone. Create this module as its own member crate in a subdirectory
named `gen_batch_driver/`: `gen_batch_driver/Cargo.toml` (package name `gen_batch_driver`)
and `gen_batch_driver/src/lib.rs`. Touch nothing outside `gen_batch_driver/`. Ensure
`cargo test` passes from the workspace root before finishing.

## Builds on one module of this workspace

This crate composes on exactly one generated sibling crate and on no third-party crate.
Depend on `gen_batch_core` (`../gen_batch_core`) and on nothing else: no serialization, no
hashing, no canonical JSON, because this driver's inputs and outputs are in-process data
structures the binding shell builds and reads, never bytes written to a store object. Use
`gen_batch_core`'s public API and do not reimplement its types or logic: consume its
`ModuleInput`, its `BatchPlan`, its `BatchError`, and reach its decisions by calling
`gen_batch_core::plan_batch` and `gen_batch_core::halted_modules`. Do not add a dependency
to reach for convenience, and do not depend on any hand-written crate or on the per-module
gen path's crate; the per-module commit is reached only through the injected runner so this
driver never binds to that path's internals. The standard library and `gen_batch_core` are
all this module uses.

## The per-module outcome

A module's gen, once run, reports back exactly one outcome. Expose a public enum
`ModuleOutcome` (deriving `Debug`, `Clone`, `Copy`, `PartialEq`, `Eq`) with exactly these
four variants, each standing for one terminal state of a delegated per-module gen:

- `Generated`: the gen ran and landed a commit that advanced the module to a new state.
- `NoOp`: the gen ran and found nothing to change (the module was already up to date, or
  the changeset was an expected no-op with an empty code-side bundle); the module stays
  clean and no new state was published. A no-op is a success, not a failure.
- `Failed`: the gen ran and did not land (its tests failed, its attribution could not be
  derived, it was blocked by an undeclared dependency, or any other loud failure the
  per-module path reports); the module's state did not advance.
- `Interrupted`: the gen did not run to a terminal decision because the process was killed
  mid-flight and the store's own recovery recorded an interrupted event; the module's state
  did not advance and the module must be retried on a later sweep.

### Whether an outcome blocks its dependents

Expose `is_blocking(outcome: ModuleOutcome) -> bool`, a total function of one outcome. It
returns true for exactly `Failed` and `Interrupted` and false for `Generated` and `NoOp`.
This is the single rule that decides whether a module's outcome feeds the halted closure: a
module that generated or no-opped landed a state its dependents may safely build on, so it
never halts them; a module that failed or was interrupted left no state its dependents can
build on, so its transitive dependents must be halted. The distinction between `Generated`
and `NoOp` is a report distinction and never a blocking distinction, and the distinction
between `Failed` and `Interrupted` is a report distinction and never a blocking distinction:
both blocking outcomes halt identically, and both non-blocking outcomes pass identically.

## Driving the sweep

Expose `drive_batch(modules: &[gen_batch_core::ModuleInput], run: &dyn Fn(&str) ->
ModuleOutcome) -> Result<BatchReport, gen_batch_core::BatchError>`. It plans the sweep, runs
it wave by wave through the injected runner, and returns the full per-module report, or
propagates the planner's cycle error without running anything.

The `modules` slice names the candidate set of the sweep, each `ModuleInput` carrying the
stale flag, the dependency list, and the planned write set the binding shell already
gathered. The `run` closure is the per-module gen path: given a module name it performs
that module's gen and returns the terminal `ModuleOutcome`. The driver calls `run` at most
once per module and only for a module it decides must actually gen.

Drive the sweep by exactly this procedure:

1. Obtain the plan by calling `gen_batch_core::plan_batch(modules)`. If it returns
   `Err(BatchError::DependencyCycle(members))`, return that same `Err` unchanged and invoke
   the runner for no module: a cyclic stale set aborts the whole sweep before any gen runs.
2. Maintain a growing set of blocking modules, initially empty: the modules whose reported
   outcome blocks their dependents.
3. Walk the plan's waves in order, earliest wave first, and within each wave walk its
   modules in the order the plan lists them (ascending by name). For each module in turn:
   - Ask the planner whether this module is already halted by asking
     `gen_batch_core::halted_modules(modules, &blocking_so_far)` and testing membership,
     where `blocking_so_far` is the set accumulated from every earlier module of the sweep.
     Because a module never appears in a wave before its stale dependencies, every module
     that could halt it has already reported by the time it is reached, so this test is
     exact. If the module is in the halted set, record its verdict as `Halted`, do not call
     `run` for it, and move to the next module.
   - Otherwise call `run(module)`, record the returned outcome as this module's verdict, and
     if `is_blocking` of that outcome is true, add the module to the blocking set.
4. Build the `BatchReport` from the plan's wave structure and the recorded verdicts: the
   report carries the same waves in the same order, each wave carrying its modules in the
   same order, each module paired with the verdict it earned. Return it as `Ok`.

The report never reorders, never drops, and never invents a module: every stale module of
the plan appears exactly once, in its planned wave and position, carrying exactly one of the
five verdicts. A halted module keeps its planned wave position even though it never ran, so
the report shows where in the sweep it would have run and why it did not.

Failure discipline is the planner's isolation rule and nothing more: a module's failure or
interruption halts exactly its transitive dependents and never reaches an independent chain,
and the sweep always continues running the modules that are not halted rather than aborting.
The driver never improvises a stop; the only sweep-wide abort is the planner's dependency
cycle, and the only per-module skip is a planner-computed halt.

### The per-module verdict and the report

Expose a public enum `ModuleVerdict` (deriving `Debug`, `Clone`, `Copy`, `PartialEq`, `Eq`)
with exactly these five variants: `Generated`, `NoOp`, `Failed`, `Interrupted`, and
`Halted`. The first four are the reported `ModuleOutcome` carried through unchanged; `Halted`
is the driver's own verdict for a module the planner halted so it never ran.

Expose a public struct `ModuleReport` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`) with
exactly two public fields: `module: String` and `verdict: ModuleVerdict`.

Expose a public struct `BatchReport` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`) with
exactly one public field: `waves: Vec<Vec<ModuleReport>>`, the per-wave reports in wave
order, each inner vector in the plan's within-wave order. An empty stale set yields an empty
outer vector.

### Rendering the report for assertion

Expose `render_report(report: &BatchReport) -> String`, a total lossless rendering used to
pin the whole report. Render each wave as its module reports joined by a comma, each module
report as `module=verdict` where the verdict is the lowercase word `generated`, `noop`,
`failed`, `interrupted`, or `halted`; join the waves with a vertical bar; an empty report
renders as the empty string. The encoding is fixed and total, so a rendered-string comparison
is a full-value comparison of the report's waves, positions, and verdicts together.

## The batch summary line

Expose `format_batch_summary(report: &BatchReport) -> String`. When the sweep produced only
generating and no-op modules, with no failed, interrupted, or halted module anywhere, return
the preserved summary line byte for byte:

        generated {generated}, skipped {skipped}

where `{generated}` is the count of `Generated` modules across every wave and `{skipped}` is
the count of `NoOp` modules across every wave. This is the exact line the flat single-writer
gen loop prints today, and a clean sweep must keep printing it unchanged so every existing
gen-family golden stays byte-identical. When the sweep contains any failed, interrupted, or
halted module the summary extends to report those counts as well; the extended form is
specified at gen time against the sanctioned Phase D report golden and is not pinned here.

## The preserved per-module skip line

Expose `format_skip_line(module: &str, target: &str) -> String` returning the preserved
up-to-date line byte for byte, with four spaces after `skip`:

        skip    {module} ({target}) up to date

This is the exact per-module line the flat gen loop prints when a module is already up to
date, and it must be reproduced verbatim so the scenarios that pin it stay byte-identical.

## Resolving the stale set and the refill set from gathered facts

The candidate set of a sweep is resolved from per-module facts the binding shell gathers by
querying the store, never by this driver reading anything. Expose a public struct
`ModuleFacts` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`) with exactly these public
fields:

- `name: String`, the module's name.
- `prompt_blob: String`, the content hash of the module's current prompt blob on disk.
- `head_prompt_blob: Option<String>`, the prompt-blob hash recorded in the module's state at
  HEAD, or `None` when the module has never been generated (no state at HEAD).
- `mapl_present: bool`, true when the module's machine-layer derivation is recorded and
  non-empty at HEAD.
- `ir_present: bool`, true when the module's intermediate-representation derivation is
  recorded and non-empty at HEAD.

### The stale set

Expose `resolve_stale(facts: &[ModuleFacts]) -> Vec<String>`. A module is stale when its
prompt blob differs from the prompt blob recorded in its HEAD state, which is exactly the
structural-diff verdict the pure planner consumes: a module with no HEAD state (`None`) has
never been generated and is stale, and a module whose `head_prompt_blob` is `Some(hash)`
with `hash` unequal to `prompt_blob` has been re-edited since its last gen and is stale. A
module whose `head_prompt_blob` equals its `prompt_blob` is code-clean and not stale. Return
the stale names sorted ascending, and set exactly these as the `stale` flag when the shell
builds the planner's `ModuleInput` records.

This is the whole of resumability. A killed sweep leaves the store as the only ledger of
progress: every module a prior partial run committed advanced its HEAD state so that its
recorded prompt blob now equals its on-disk prompt blob, and `resolve_stale` therefore drops
it from the next sweep with no ad-hoc resume file to read and no completed module regenerated;
every module that failed, was interrupted, or never ran still carries a HEAD prompt blob that
differs from disk (or none at all) and is resolved stale again, so the next sweep retries
exactly the unfinished work. A module that was killed mid-commit is healed by the store's own
attempt-marker recovery inside the per-module path on its next run, which this driver relies
on and never reimplements.

### The refill set

Expose `resolve_refill(facts: &[ModuleFacts]) -> Vec<String>`. A module needs a derivation
refill when it is code-clean (not stale by `resolve_stale`) yet is missing a derivation the
snapshot should carry: its machine-layer derivation is absent or empty (`mapl_present` is
false) or its intermediate-representation derivation is absent or empty (`ir_present` is
false). Return the refill names sorted ascending.

A code-stale module is never in the refill set even when its derivations are empty, because a
full code gen for it will produce fresh derivations as part of landing its new state; refill
is the concern of a module whose code will not change but whose derivation documents a prior
run left unwritten. The refill set closes the empty-machine-layer and absent-intermediate
class the whole-changeset regeneration exists to fix. The binding shell drives it as a second
pass after the code-gen waves, delegating each refill to the per-module path's derivation-only
operation, which produces derivation events without re-running the coding agent or changing
the module's code; those per-module derivation refills touch only each module's own derivation
domain and carry no dependency edges, so they need no wave ordering among themselves.

## Fixtures the tests pin

These fixtures are referenced by name in the test suite. The `D_` fixtures are candidate sets
of `gen_batch_core::ModuleInput` records driven through `drive_batch` with a stub runner; the
`F_` fixtures are lists of `ModuleFacts`. A `D_` fixture's `outcomes` field lists the outcome
the stub runner returns for each module named, as `module=outcome` pairs; a module absent from
the `outcomes` list is one the sweep must halt and therefore never runs, so the stub runner is
never asked for it, and a stub asked for an unlisted module is a test failure. Each `ModuleInput`
field left unstated takes its natural value: `deps` and `writes` default to empty and `stale`
defaults to true. Every `D_` topology is the same module shape the pure planner pins under the
matching `G_` name, so the wave structure each fixture drives through is exactly the planner's.

- **D_INDEPENDENT**: three stale modules `a`, `b`, `c`, no dependencies, disjoint write sets
  `a/lib.rs`, `b/lib.rs`, `c/lib.rs`. The plan is the single wave `a,b,c`.
- **D_LINEAR**: three stale modules with disjoint write sets `a/lib.rs`, `b/lib.rs`, `c/lib.rs`;
  `b` depends on `a` and `c` depends on `b`. The plan is the three waves `a|b|c`.
- **D_DIAMOND**: four stale modules `a`, `b`, `c`, `d` with disjoint write sets; `b` and `c`
  each depend on `a`, and `d` depends on both `b` and `c`. The plan is `a|b,c|d`.
- **D_HALT**: four stale modules `a`, `b`, `c`, `d` with disjoint write sets; `b` and `c` each
  depend on `a`, and `d` is independent. The plan is `a,d|b,c`.
- **D_TWOCHAIN**: four stale modules with disjoint write sets in two independent chains, `b`
  depends on `a` and `d` depends on `c`. The plan is `a,c|b,d`.
- **D_GROUPED_DEP**: three stale modules; `a` and `b` both write `grp/lib.rs`, `c` writes
  `c/lib.rs` and depends on `a`. `a` and `b` share one write domain and `c` is its own; the
  plan is `a|b,c`, `b` deferred out of the first wave for the shared domain and joining `c` in
  the second wave.
- **D_NONE**: three modules `a`, `b`, `c`, none stale. The plan has no waves.
- **D_CYCLE**: two stale modules `a` and `b` where `a` depends on `b` and `b` depends on `a`;
  `plan_batch` rejects it with `DependencyCycle` carrying `a,b`.

- **F_FRESH**: three modules `a`, `b`, `c`, each with a distinct `prompt_blob`,
  `head_prompt_blob` of `None`, and both derivation flags false. All are stale (never
  generated) and none need refill (a stale module is never a refill).
- **F_RESUME**: three modules where `a` has already been committed by a prior partial run
  (`head_prompt_blob` equals its `prompt_blob`, both derivation flags true) while `b` and `c`
  each still carry a `head_prompt_blob` that differs from their `prompt_blob`. The stale set is
  `b,c` and the refill set is empty: the already-committed `a` is dropped with no resume file.
- **F_CLEAN_COMPLETE**: two modules `a` and `b`, each code-clean (`head_prompt_blob` equals
  `prompt_blob`) with both derivation flags true. The stale set is empty and the refill set is
  empty: a true no-op sweep.
- **F_REFILL_MAPL**: two modules `a` and `b`, each code-clean, each with `mapl_present` false
  and `ir_present` true. The stale set is empty and the refill set is `a,b`.
- **F_REFILL_IR**: two modules `a` (code-clean, both derivation flags true) and `b` (code-clean,
  `mapl_present` true, `ir_present` false). The stale set is empty and the refill set is `b`.
- **F_STALE_NO_REFILL**: one module `a` that is code-stale (`head_prompt_blob` differs from
  `prompt_blob`) and has `mapl_present` false and `ir_present` false. The stale set is `a` and
  the refill set is empty: a code-stale module is a code gen, never a refill.

## Test and code discipline

The frontmatter test suite is a contract, not a sketch. Each case in it is realized by its own
dedicated test function that exercises only that case, so the number of dedicated tests is at
least the number of frontmatter cases. Never fold two or more cases into one shared test, and a
single test that loops over a table of fixtures never counts as the dedicated test any of those
fixtures requires: such a combined test may exist only as an extra. Two cases that hand the
same fixture to different functions, or the same fixture and function while asserting a
different property of the result, or the same fixture with a different runner outcome map, are
distinct cases, each owed its own dedicated test.

Enumerate the case families by name, each owed its own dedicated verbatim test. The blocking
cases: generated non-blocking, no-op non-blocking, failed blocking, interrupted blocking, each
its own test asserting the exact boolean. The report cases, each driving its named `D_` fixture
with its named outcome map through `drive_batch` and asserting the whole rendered report string:
the all-generating diamond (`a=generated|b=generated,c=generated|d=generated`), the all-no-op
single wave (`a=noop,b=noop,c=noop`), the mixed gen-and-no-op single wave
(`a=generated,b=noop,c=generated`), the isolated failure (`a=failed,d=generated|b=halted,c=halted`),
the first-module chain failure (`a=failed|b=halted|c=halted`), the mid-chain failure
(`a=generated|b=failed|c=halted`), the two-chain double failure (`a=failed,c=failed|b=halted,d=halted`),
the interrupted first module (`a=interrupted|b=halted|c=halted`), the interrupted middle module
(`a=generated|b=interrupted,c=generated|d=halted`), the no-op first module
(`a=noop|b=generated|c=generated`), the domain-serialized sibling (`a=failed|b=generated,c=halted`),
and the empty sweep (the empty string), each its own test. The invocation-trace cases, each
driving its named fixture and asserting the whole runner-invocation trace string: the isolated
failure (`a,d`), the first-module chain failure (`a`), the mid-chain failure (`a,b`), the
two-chain double failure (`a,c`), the interrupted first module (`a`), the interrupted middle
module (`a,b,c`), the domain-serialized sibling (`a,b`), and the all-generating diamond
(`a,b,c,d`), each its own test. The cycle case: `D_CYCLE` returns `DependencyCycle` carrying
`a,b` and the runner is invoked for no module (an empty trace), asserted as one test on the one
result. The stale-and-refill cases, each on its named `F_` fixture: the fresh never-generated
set (stale `a,b,c`, refill empty), the resumed sweep (stale `b,c`, refill empty), the clean and
complete snapshot (stale empty, refill empty), the empty-machine-layer refill (stale empty,
refill `a,b`), the absent-intermediate refill (stale empty, refill `b`), the code-stale
non-refill (stale `a`, refill empty), and the fresh-no-refill projection (refill empty), each
its own test. The preserved-string cases: the clean-sweep summary (`generated 2, skipped 1`)
and the up-to-date skip line (`skip    greeting (rust) up to date`), each its own test.

Inside a case's dedicated test, build exactly the fixture that case names, module for module
with its literal names, dependency lists, write-set paths, stale flags, and fact fields copied
verbatim from the fixture description; supply the case's exact runner outcome map where the case
drives `drive_batch`, using a stub runner that returns the mapped `ModuleOutcome` for a named
module and records the module name it was asked for so the invocation trace can be asserted, and
that treats a request for any module absent from the outcome map as a test failure; hand the
fixture to the named function; and assert the case's pinned expectation verbatim. Assert the
full returned value, never a projection of it: no length-only check, no membership-only check,
no first-element check, and no weakening of a pinned equality into an `is_ok` or an inequality.
Where the pinned expectation is written as an encoded string, render the returned value into
that exact encoding and compare the whole rendered string to the literal; a report renders as
its waves in order, each wave its `module=verdict` pairs joined by a comma, the waves joined by
a vertical bar, an empty report the empty string; a trace renders as the runner-invocation
module names in invocation order joined by a comma, an empty trace the empty string; a stale set
or a refill set or a cycle member list renders as its names joined by a comma. The cycle case
compares both the error's member names and the empty trace, so neither is left unasserted, and
the resolve cases that pin both a stale set and a refill set compare both, so neither field is
left unasserted.

The named-substitution prohibitions for this module are strict, because its verdicts and its
separators are confusable. Never render `Generated` where a case pins `noop`, `failed`,
`interrupted`, or `halted`, and never `NoOp`, `Failed`, `Interrupted`, or `Halted` where a case
pins a different verdict: the distinction between a module that generated a new state and a
module that no-opped, and the distinction between a module whose own gen `failed`, a module that
was `interrupted` mid-flight, and a module that was `halted` because an upstream module did not
land, are the load-bearing semantics of the report and are never conflated. A `halted` module is
one the driver never ran; a `failed` module is one the runner ran and reported failed; never
render one where the other is pinned, and never invoke the runner for a module a case reports as
`halted`. Never emit the wave separator vertical bar where a case pins the comma of a single
shared wave, nor the comma where a case pins the bar of separate waves: `D_INDEPENDENT` pins the
one wave `a,b,c` and `D_LINEAR` pins the three waves `a|b|c`, and neither discharges the other.
Never widen a stale set to include a module a case leaves code-clean, and never narrow it: the
resumed sweep pins exactly `b,c`, dropping the committed `a`. Never move a module from the refill
set into the stale set or the reverse: the code-stale non-refill case pins stale `a` and refill
empty, and the empty-machine-layer case pins stale empty and refill `a,b`. Each pinned token is
transcribed exactly as its case names it. The preserved lines are byte-exact: the summary is
`generated 2, skipped 1` with its one comma and its exact spacing, and the skip line is
`skip    greeting (rust) up to date` with exactly four spaces after `skip`.

The cases that share a fixture but differ in the asserted property or the outcome map never
discharge one another. The isolated-failure report case and the isolated-failure trace case
assert two different properties of one driven fixture and are each their own test; the
interrupted-first-module case and the failed-first-module case differ only in the outcome the
runner reports and are each their own test; the fresh-set stale-and-refill case and the
fresh-no-refill case assert a wider and a narrower projection of one fixture and are each their
own test. None of these sibling groups may collapse into a shared test.

Closing mandate on one-to-one case fidelity. Every case in the frontmatter test suite above,
without exception, is realized by exactly one dedicated test that builds that case's own fixture
with its literal values copied verbatim, supplies its exact runner outcome map where one is
named, hands it to the named function, and asserts that case's own pinned expectation, neither
narrower nor recomputed. A test that inspects a narrower property than its case declares, that
swaps in a lighter or neighboring fixture, that weakens a pinned equality into an `is_ok` or
membership-only check, or that reuses a sibling case's outcome map or expectation, does not
discharge the case and leaves it untested. Supplemental tests beyond the suite are named for
what they add and are never counted as, nor substituted for, any suite case's dedicated test.
The number of dedicated tests is therefore at least the number of frontmatter cases, and each
case above is discharged by its own verbatim test.

Reach every planner decision through `gen_batch_core`'s public API and never reimplement it: the
waves come from `gen_batch_core::plan_batch`, the halted closure from
`gen_batch_core::halted_modules`, and the cycle error is `gen_batch_core::BatchError` propagated
unchanged; this driver adds the outcome taxonomy, the run walk, the report, the summary, and the
stale and refill resolution, and nothing that duplicates the planner's scheduling, domain, or
halting arithmetic.

Write no explanatory line or block comments in the generated code, and no doc comment on any
private item. The crate keeps its module-level `//!` summary. Every public type, every public
enum variant, and every public function carries a `///` doc comment restating its contract; a
public struct field carries a `///` doc comment only where its name alone does not convey the
contract, and simply named fields may carry none. The private helper functions and private
constants of this module carry no doc comment. Beyond the module summary and these public-item
doc comments the code carries no commentary of any kind. Use no em dashes anywhere in the
generated code, including inside string literals and doc comments.
