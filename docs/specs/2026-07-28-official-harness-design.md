# Official harness design

Date: 2026-07-28. Status: draft for maintainer review. Approval required
before S6 begins (spec: docs/specs/2026-07-27-deterministic-compiler-plan.md,
"The official harness" section). Nothing here may add requirements to the
language; every interaction below goes through the public contracts (compile
artifacts, receipts, commit, notes, the query API) and nothing else.

## Position

The harness is a separate product: the thing that invokes models, runs
toolchains, schedules work, and decides policy. The language never imports it,
never names it, and treats it as one client among any. Everything the harness
knows arrives through `napl compile` output and the query API; everything it
produces enters through `napl commit --receipt` and `napl notes`. A competing
harness with the same contracts is a first-class citizen by construction.

## Responsibilities (owned here, banned from the language)

1. **Generation.** Prompt assembly from compile artifact slices, model and
   provider selection, retries, streaming, completion parsing. The artifact
   slice is the entire generation context: the harness adds provider
   ceremony, never semantic content.
2. **Target toolchain adapters and gate inference.** Adapters infer gate
   commands from the project's own tool configuration: Cargo.toml implies
   cargo test and clippy; tsconfig.json implies tsc --noEmit even under Vite;
   a vitest config implies vitest run. Explicit harness config overrides
   inference. Adapter output is normalized diagnostics plus gate
   observations recorded into receipts as evidence, never enforced by the
   language.
3. **Witnessed execution.** Gate commands run by the harness bind their
   observations to the exact candidate tree hash they ran against: command,
   argv, exit status, duration, bounded output digest, candidate hash.
   Scavenged output (logs the harness did not itself run) can never bind to
   exact bytes and is recorded as reported, never measured.
4. **Policy.** The require-green-gates default before commit; score gates
   (clippy-max, fallow) per the issue #41 relocation; width and scheduling;
   retry budgets; model tiering. All policy, all overridable, none visible
   to the language.
5. **Telemetry.** Usage capture per provider format, receipt assembly,
   evidence attachment within the S1 bounds.

## Shape

A thin CLI (`naplh` working name) plus a library core, TypeScript, in this
repository under apps/ or a sibling package (final placement is a maintainer
call at S5, it does not affect the design). Subcommands:

- `naplh gen [--module <m>] [--width N]`: compile, plan waves, generate,
  gate, commit; the daily driver replacing `napl gen`.
- `naplh gates [--candidate <dir>]`: run inferred gates against a candidate,
  emit witnessed observations.
- `naplh receipt assemble`: build a receipt from a generation transcript
  plus gate observations.
- `naplh policy show`: print effective policy after inference and overrides.

## Loop contract

For each module wave from `napl compile`: assemble prompt from the artifact
slice, invoke the selected model, materialize the candidate tree, run
inferred gates witnessed, assemble the receipt (sliceHash, inputKey,
baseStateKey, base snapshot hashes, candidate tree hash, output manifest,
then usage, gate observations, notes), call `napl commit`. On decision-table
outcomes: `stale-input` and `base-output-changed` recompile and regenerate;
`write-conflict` surfaces to the operator; `lock-contended` retries with
backoff. Terminal outcomes never retry unchanged; they surface with the
machine-readable code. Width is a policy knob; the language's parallelism
invariant makes width safe, the harness only chooses how much to use.

## Model selection

Per-module tiering as policy data: default tier, spec-changing escalation,
mechanical demotion. The current lock.json model semantics migrate here at
S6: model choice was never semantic and leaves the store's semantic layer
(recorded in receipts as provenance instead). The harness owns flips
centrally when parallel lanes run.

## Bootstrap obligation (S5 acceptance, gate 26)

The harness must regenerate modules of the deterministic core itself end to
end (compile, generate, gate, commit) with recorded surfaces unchanged and
the compiler binary rebuilding from the result, plus the parallel proof
re-run through the new path, before `gen` is removed in S6.

## Non-goals

No transport server, no daemon, no queue in release one: a CLI over the
public contracts. No gate result ever becomes a commit precondition inside
the language. No harness-private store state: everything durable lives in
receipts and notes. No prompt content invented outside the artifact slice.

## Open maintainer decisions

1. Package placement: this repo (apps/harness) vs sibling repo. Default
   proposal: this repo until S9, then revisit.
2. Working name `naplh` vs a real name.
3. Whether `naplh gen` keeps the word gen (user-facing muscle memory) after
   `napl gen` dies, or takes a new verb to avoid confusion.
4. Default width and retry budget numbers for release one.
