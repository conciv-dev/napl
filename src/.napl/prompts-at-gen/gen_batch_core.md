# Batch gen planner: the pure changeset compiler core

This module is the pure planner at the heart of the NAPL changeset compiler. When a
user edits any number of prompts across any number of modules and runs `napl gen`
with no arguments, the command must compile the whole change in one operation:
discover which modules went stale, order them so dependents follow their
dependencies, group them into concurrency waves whose members can gen at the same
time without contending, run those waves, and print one per-module verdict report.
Everything in that sentence except the running and the reporting device is a pure
function of data, and this module owns exactly those pure functions.

It touches no filesystem, no clock, and no source of randomness. Its inputs are
plain data the wave driver has already gathered: the list of candidate modules,
each with its declared dependencies, its planned write set, and a stale flag the
structural diff produced. Its outputs are plain data the driver consumes: the stale
set, the conflict-domain assignment, the ordered waves, the halted set after a
failure, and the per-module verdict table. Every rule below is total and
deterministic, so every rule is a conformance-pinned function, not a described
intention.

This module is a pure planner and nothing more. It does not mint the `batchId` that
stamps a sweep's events; that identity is assigned by the wave driver `cmd_gen_io`,
because it is a provenance concern that needs an identity source outside pure data,
and none of this module's outputs carry it. It does not allocate gen ordinals;
ordinal allocation happens inside the commit critical section of `store_io`. It does
not acquire locks, stage crates, or run agents; it only decides what the driver
should do, in what order, and how to describe the result.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned
by the toolchain, leave it alone. Create this module as its own member crate in a
subdirectory named `gen_batch_core/`: `gen_batch_core/Cargo.toml` (package name
`gen_batch_core`) and `gen_batch_core/src/lib.rs`. Touch nothing outside
`gen_batch_core/`. Ensure `cargo test` passes from the workspace root before
finishing.

## No dependencies

This crate stands alone. It depends on no other crate of this workspace and on no
third-party crate: it needs no serialization, no hashing, and no canonical JSON,
because its inputs and outputs are in-process data structures the driver builds and
reads, never bytes written to a store object. Do not add a dependency to reach for
convenience. The standard library is all this module uses.

## The input

Expose a public struct `ModuleInput` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`)
with exactly these public fields:

- `name: String`, the module's name, the identity used everywhere in the outputs.
- `deps: Vec<String>`, the names this module declares as dependencies (its `deps:`
  frontmatter). Names here that are not themselves stale modules carry no scheduling
  weight, because a non-stale dependency already sits at HEAD and is not a concurrent
  writer; only edges between two stale modules order the batch.
- `writes: Vec<String>`, the module's planned write set: the domain-owned paths a gen
  for this module would stage (its output crate directory entries and its per-module
  derivation documents). This planner receives the already-computed path set and
  never derives it from layout rules; deriving the write set from a module and its
  target layout is the driver's job.
- `stale: bool`, the structural-diff verdict: true when the module's prompt blob
  differs from its HEAD module-state, so it must regenerate.

Every function below takes a `&[ModuleInput]` naming the candidate set of a sweep.
The order of that slice never affects any output; every output is deterministically
ordered by module name.

## The stale set

Expose `stale_set(modules: &[ModuleInput]) -> Vec<String>`. It returns the names of
exactly the modules whose `stale` flag is true, sorted ascending by name. This is the
set the whole plan operates over: a module that did not go stale is not regenerated,
does not take part in domain grouping, and never appears in a wave or a verdict. An
input with no stale modules yields an empty vector.

## Conflict domains from planned write sets

Expose `assign_domains(modules: &[ModuleInput]) -> Vec<DomainAssignment>`. A conflict
domain is a maximal group of stale modules whose planned write sets overlap: two
stale modules belong to the same domain when their write sets intersect on any path,
and the relation is transitive, so if module a shares a path with b and b shares a
path with c then a, b, and c are all one domain even when a and c share nothing
directly. Grouped crates, whose modules write into the same crate directory, land in
one domain by exactly this rule. Two modules whose write sets are disjoint are in
different domains, and a module with an empty write set intersects nothing and is
therefore always its own singleton domain.

Compute the grouping only over the stale modules, never over the non-stale ones: a
non-stale module sharing a path with a stale one is not a concurrent writer and must
not pull the stale module into a larger domain.

Every domain carries a stable id: the lexicographically smallest module name among
its members. A singleton domain's id is the module's own name. Return one
`DomainAssignment` per stale module, sorted ascending by the module's name.

Expose a public struct `DomainAssignment` (deriving `Debug`, `Clone`, `PartialEq`,
`Eq`) with exactly two public fields: `module: String`, the stale module, and
`domain: String`, its domain id.

## The waves

Expose `plan_batch(modules: &[ModuleInput]) -> Result<BatchPlan, BatchError>`. It
produces the complete batch plan: the stale set, the domain assignment, and the
ordered concurrency waves.

A wave is a set of stale modules that may gen at the same time. Two constraints
govern wave membership, both mandatory:

- **No dependency edge, direct or transitive.** A module appears in a strictly later
  wave than every one of its stale dependencies, so no dependent ever runs before or
  beside a module it depends on.
- **Disjoint conflict domains.** No two modules in one wave share a domain, so no two
  concurrent gens ever contend for the same domain lock.

Compute the waves by deterministic list scheduling. Maintain the set of stale modules
not yet placed. Repeat until none remain: form the ready set, the not-yet-placed
modules all of whose stale dependencies have already been placed in an earlier wave;
consider the ready modules in ascending name order and admit each to the current wave
unless its domain is already occupied by a module admitted to this same wave, in
which case it is deferred and reconsidered in a later wave; the modules admitted this
pass form the next wave, sorted ascending by name. This scheme guarantees both
constraints: a module is placed only after all its stale dependencies, so it lands in
a later wave than any transitive dependency, and a domain is claimed at most once per
wave. The tie-break is fixed: ready modules are considered by ascending name, the
first module to claim a domain occupies the wave and any later same-domain module
defers, and waves are emitted earliest first. An empty stale set yields an empty wave
list.

If at some pass the not-yet-placed set is non-empty but the ready set is empty, the
stale modules contain a dependency cycle and no valid ordering exists. Return
`BatchError::DependencyCycle` carrying the names still unplaced, sorted ascending.
The function is total: it either returns a plan or this one error, and never panics.

Expose a public struct `BatchPlan` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`)
with exactly these public fields: `stale: Vec<String>` (equal to `stale_set` of the
same input), `domains: Vec<DomainAssignment>` (equal to `assign_domains` of the same
input), and `waves: Vec<Vec<String>>` (the ordered waves, each inner vector sorted
ascending by name, the outer vector in wave order).

Expose a public enum `BatchError` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`) with
exactly the variant `DependencyCycle(Vec<String>)`, carrying the sorted names of the
modules caught in the cycle.

## Halted modules after failures

Expose `halted_modules(modules: &[ModuleInput], failed: &[String]) -> Vec<String>`.
Given the names of the stale modules whose gen ran and failed, it returns the stale
modules that must be halted: every stale module that transitively depends on a failed
module and is not itself in the failed set. A dependent of a halted module is itself
halted, so the relation follows dependency edges downstream to their full closure. A
name in `failed` that is not a stale module is ignored, keeping the function total.
An empty failed set yields an empty halted set. The result is sorted ascending by
name and never contains a name from the failed set.

A failure never reaches across independent chains: a module in an unrelated chain,
with no dependency path leading through a failed module, is not halted. This is the
isolation the changeset compiler promises, that a failed module halts its dependents
but not the rest of the sweep.

## The per-module verdict report

Expose `classify_batch(modules: &[ModuleInput], failed: &[String]) -> Vec<ModuleVerdict>`.
Given the failed set, it returns one verdict for every stale module, sorted ascending
by name: `Failed` for a module in the failed set (its own gen ran and failed),
`Halted` for a module that never ran because a module it transitively depends on
failed (exactly the modules `halted_modules` reports), and `Passed` for every other
stale module. A failed name that is not a stale module contributes no verdict and is
ignored. With an empty failed set every stale module passes.

Expose a public struct `ModuleVerdict` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`)
with exactly two public fields: `module: String` and `verdict: Verdict`. Expose a
public enum `Verdict` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`) with exactly the
variants `Passed`, `Failed`, and `Halted`.

## Fixtures the tests pin

These fixtures are referenced by name in the test suite. Each is a list of
`ModuleInput` records; a field left unstated below takes its natural empty or true
value: `deps` and `writes` default to empty, and `stale` defaults to true unless the
fixture says a module is not stale. Every expectation below is the exact value the
reference computation `gen-batch-ref.py` pins.

- **G_INDEPENDENT**: three stale modules `a`, `b`, `c`, no dependencies, write sets
  `a/lib.rs`, `b/lib.rs`, `c/lib.rs` respectively (all disjoint). `stale_set` is
  `a,b,c`; `assign_domains` is `a=a,b=b,c=c`; the waves are the single wave `a,b,c`.
- **G_LINEAR**: three stale modules with write sets `a/lib.rs`, `b/lib.rs`, `c/lib.rs`;
  `b` depends on `a` and `c` depends on `b`. `stale_set` is `a,b,c`; the waves are
  `a|b|c`, one module per wave.
- **G_DIAMOND**: four stale modules `a`, `b`, `c`, `d` with disjoint write sets;
  `b` and `c` each depend on `a`, and `d` depends on both `b` and `c`. The waves are
  `a|b,c|d`: the two middle modules share the second wave.
- **G_GROUPED**: two stale modules `a` and `b`, no dependencies, both writing the same
  path `grp/lib.rs`. `assign_domains` is `a=a,b=a` (one domain, id `a`); the waves are
  `a|b`, serialized because they share a domain.
- **G_GROUPED2**: two stale modules given in input order `m` then `b`, no
  dependencies, both writing `grp/lib.rs`. `assign_domains` is `b=b,m=b`: the domain
  id is the smallest member name `b`, not the first listed.
- **G_CHAIN_DOMAIN**: three stale modules with no dependencies; `a` writes `p`, `b`
  writes both `p` and `q`, `c` writes `q`. The overlap is transitive, so
  `assign_domains` is `a=a,b=a,c=a` (one domain), and the waves are `a|b|c`, every
  member serialized.
- **G_EMPTYWRITES**: two stale modules `a` and `b`, no dependencies, both with empty
  write sets. `assign_domains` is `a=a,b=b`: empty write sets never intersect, so the
  modules stay singleton domains.
- **G_GROUPED_DEP**: three stale modules; `a` and `b` both write `grp/lib.rs`, `c`
  writes `c/lib.rs` and depends on `a`. `assign_domains` is `a=a,b=a,c=c`; the waves
  are `a|b,c`: `b` defers out of the first wave for the shared domain and joins `c`,
  which becomes ready once `a` is placed, in the second wave.
- **G_MIXED_STALE**: four modules where `a` (writes `a/lib.rs`) and `c` (writes
  `c/lib.rs`, depends on `b`) are stale, and `b` (writes `b/lib.rs`) and `d` (writes
  `d/lib.rs`) are not stale. `stale_set` is `a,c`; `assign_domains` is `a=a,c=c`; the
  waves are the single wave `a,c`, because `c`'s only dependency `b` is not stale and
  carries no scheduling weight.
- **G_NONE_STALE**: three modules `a`, `b`, `c`, none stale. `stale_set` is empty and
  the waves are empty.
- **G_NEW**: one stale module `x`, no dependencies, write set `x/lib.rs`, standing for
  a brand-new module whose crate does not exist in HEAD yet. `stale_set` is `x` and
  the waves are the single wave `x`; the planner needs no HEAD lookup and treats the
  unborn module like any other.
- **G_CYCLE**: two stale modules `a` and `b` where `a` depends on `b` and `b` depends
  on `a`. `plan_batch` returns `BatchError::DependencyCycle` carrying `a,b`.
- **G_HALT**: four stale modules `a`, `b`, `c`, `d` with disjoint write sets; `b` and
  `c` each depend on `a`, and `d` is independent. With no failures every module
  passes. With `a` failed, `halted_modules` is `b,c` and the verdicts are
  `a=failed,b=halted,c=halted,d=passed`: the unrelated module `d` still passes.
- **G_TWOCHAIN**: four stale modules with disjoint write sets forming two independent
  chains, `b` depends on `a` and `d` depends on `c`. With `a` and `c` both failed the
  verdicts are `a=failed,b=halted,c=failed,d=halted`: each failure halts only its own
  chain's dependent.
- **G_NONSTALE_SHARE**: two modules `a` (stale) and `b` (not stale), both writing
  `grp/lib.rs`. `assign_domains` is `a=a`: the non-stale module is not a concurrent
  writer and is neither grouped nor listed.

The failed-set inputs the suite pins: `G_HALT` with no failures and with `a` failed;
`G_LINEAR` with `a` failed (`halted` is `b,c`, verdicts `a=failed,b=halted,c=halted`),
with `b` failed (`halted` is `c`, verdicts `a=passed,b=failed,c=halted`), with no
failures (`halted` empty), and with the non-member name `z` failed (`halted` empty);
and `G_TWOCHAIN` with `a` and `c` failed.

## Test and code discipline

The frontmatter test suite is a contract, not a sketch. Each case in it is realized
by its own dedicated test function that exercises only that case, so the number of
dedicated tests is at least the number of frontmatter cases. Never fold two or more
cases into one shared test, and a single test that loops over a table of fixtures
never counts as the dedicated test any of those fixtures requires: such a combined
test may exist only as an extra. Two cases that hand the same fixture to different
functions, or the same fixture and function with a different failed set, or that
assert a different property of the same result, are distinct cases, each owed its own
dedicated test.

Enumerate the case families by name, each owed its own dedicated verbatim test. The
stale-set cases: the mixed-flags case (`G_MIXED_STALE`, stale `a,c`), the none-stale
case (`G_NONE_STALE`, empty), and the all-stale case (`G_INDEPENDENT`, stale
`a,b,c`), each its own test. The domain-assignment cases: disjoint domains
(`G_INDEPENDENT`, `a=a,b=b,c=c`), the two-module group (`G_GROUPED`, `a=a,b=a`), the
transitive three-module group (`G_CHAIN_DOMAIN`, `a=a,b=a,c=a`), the empty-write-set
singletons (`G_EMPTYWRITES`, `a=a,b=b`), the smallest-name id (`G_GROUPED2`,
`b=b,m=b`), and the stale-only grouping (`G_NONSTALE_SHARE`, `a=a`), each its own
test. The wave cases: the single independent wave (`G_INDEPENDENT`, `a,b,c`), the
linear chain (`G_LINEAR`, `a|b|c`), the diamond (`G_DIAMOND`, `a|b,c|d`), the grouped
serialization (`G_GROUPED`, `a|b`), the transitive-domain serialization
(`G_CHAIN_DOMAIN`, `a|b|c`), the domain-plus-dependency combination (`G_GROUPED_DEP`,
`a|b,c`), the empty stale set (`G_NONE_STALE`, empty), the new module (`G_NEW`, `x`),
and the non-stale-dependency case (`G_MIXED_STALE`, `a,c`), each its own test. The
whole-plan case: `G_GROUPED_DEP` asserting the `BatchPlan` fields together, stale
`a,b,c`, domains `a=a,b=a,c=c`, waves `a|b,c`. The cycle cases: the rejection
(`G_CYCLE`, `DependencyCycle`) and the sorted member names (`G_CYCLE`, `a,b`), each
its own test. The halted-set cases: direct dependents (`G_HALT` failed `a`, `b,c`),
transitive dependents (`G_LINEAR` failed `a`, `b,c`), the mid-chain failure
(`G_LINEAR` failed `b`, `c`), no failures (`G_LINEAR` failed none, empty), and the
non-member failure (`G_LINEAR` failed `z`, empty), each its own test. The verdict
cases: all-pass (`G_HALT` failed none), the isolated failure (`G_HALT` failed `a`,
`a=failed,b=halted,c=halted,d=passed`), the chain failure (`G_LINEAR` failed `a`,
`a=failed,b=halted,c=halted`), the mid-chain failure (`G_LINEAR` failed `b`,
`a=passed,b=failed,c=halted`), and the two-chain double failure (`G_TWOCHAIN` failed
`a` and `c`, `a=failed,b=halted,c=failed,d=halted`), each its own test.

Inside a case's dedicated test, build exactly the fixture that case names, module for
module with its literal names, dependency lists, write-set paths, and stale flags
copied verbatim from the fixture description, hand it (with the case's exact failed
set where the function takes one) to the named function, and assert the case's pinned
expectation verbatim. Assert the full returned value, never a projection of it: no
length-only check, no membership-only check, no first-element check, and no weakening
of a pinned equality into an `is_ok` or an inequality. Where the pinned expectation is
written above as an encoded string, render the returned value into that exact encoding
and compare the whole rendered string to the literal, and where the pin names a
structured result compare the whole structure. The encodings are fixed and total, so
a rendered-string comparison is a full-value comparison: a wave list renders as its
waves in order, each wave its member names joined by a comma, the waves joined by a
vertical bar, an empty wave list rendering as the empty string; a stale set or a
halted set or a cycle member list renders as its names joined by a comma; a domain
assignment renders as each `module=domain` pair, in the assignment's order, joined by
a comma; a verdict report renders as each `module=verdict` pair, in the report's
order, joined by a comma, the verdict written as the lowercase word `passed`,
`failed`, or `halted`. The whole-plan case compares all three `BatchPlan` fields, the
stale set, the domain assignment, and the waves, each to its own pin, so no field is
left unasserted.

The named-substitution prohibitions for this module are strict, because its verdicts
and its separators are confusable. Never render `Passed` where a case pins `halted`
or `failed`, never `Failed` where a case pins `halted` or `passed`, and never
`Halted` where a case pins `failed` or `passed`: the distinction between a module
whose own gen `failed` and a module that was `halted` because an upstream module
failed is the load-bearing semantic of the report and is never conflated. Never emit
the wave separator vertical bar where a case pins the comma of a single shared wave,
nor the comma where a case pins the bar of separate waves: `G_INDEPENDENT` pins the
one wave `a,b,c` and `G_LINEAR` pins the three waves `a|b|c`, and neither discharges
the other. Never emit a domain id other than the smallest member name a case pins:
`G_GROUPED2` pins `b`, never `m`. Never widen a stale set to include a module a case
leaves non-stale, and never narrow it: `G_MIXED_STALE` pins exactly `a,c`. Each
pinned token is transcribed exactly as its case names it.

The cases that share a fixture but differ in the failed set or in the asserted
property never discharge one another. The five `G_LINEAR` halted cases and the two
`G_LINEAR` verdict cases each pass their own failed set and assert their own pin; the
`G_HALT` all-pass verdict case and the `G_HALT` isolated-failure verdict case differ
only in the failed set and are each their own test; the `G_INDEPENDENT` stale case,
domain case, and wave case assert three different properties of one fixture and are
each their own test; the `G_CYCLE` rejection case and member-name case assert two
different properties of the one error and are each their own test. None of these
sibling groups may collapse into a shared test.

Closing mandate on one-to-one case fidelity. Every case in the frontmatter test suite
above, without exception, is realized by exactly one dedicated test that builds that
case's own fixture with its literal values copied verbatim, hands it and any pinned
failed set to the named function, and asserts that case's own pinned expectation,
neither narrower nor recomputed. A test that inspects a narrower property than its
case declares, that swaps in a lighter or neighboring fixture, that weakens a pinned
equality into an `is_ok` or membership-only check, or that reuses a sibling case's
failed set or expectation, does not discharge the case and leaves it untested. Two
cases that share a fixture but differ in the function invoked, the failed set passed,
or the property asserted are separate cases, each owed its own verbatim test.
Supplemental tests beyond the suite are named for what they add and are never counted
as, nor substituted for, any suite case's dedicated test. The number of dedicated
tests is therefore at least the number of frontmatter cases, and each case above is
discharged by its own verbatim test.

Write no explanatory line or block comments in the generated code, and no doc comment
on any private item. The crate keeps its module-level `//!` summary. Every public
type, every public enum variant, and every public function carries a `///` doc
comment restating its contract; a public struct field carries a `///` doc comment
only where its name alone does not convey the contract, and simply named fields may
carry none. The private helper functions and private constants of this module carry
no doc comment. Beyond the module summary and these public-item doc comments the code
carries no commentary of any kind. Use no em dashes anywhere in the generated code,
including inside string literals and doc comments.
