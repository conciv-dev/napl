# Architecture: building the toolchain from prompts

The shipping `napl` is a native Rust binary whose own `napl-core` and `napl-cli`
logic, and its pure `napl-lsp` transforms, are generated from `.napl` prompts in
`src/`; the generated crates ship and are consumed by path, and what stays
hand-written is a small permanent glue inventory. This document describes how that
build works, what "the toolchain regenerates itself" means precisely, and which
surface is hand-written by design.

The prompts are the source of truth. The Rust implementation is a build artifact
derived from them, exactly the way a compiler's output is derived from its input,
and it is inspectable, tested, and traceable but not hand-edited.

## How the toolchain builds from prompts

Each toolchain module is a `.napl` prompt: behavior prose plus that module's unit
tests expressed as `given`/`expect` data in frontmatter. `napl gen rust` runs the
same pipeline the product uses on any prompt.

```
src/<module>.napl                   prompt: behavior prose + tests as given/expect
        |  napl gen rust  (coding agent, cwd = .napl/src/rust/<module>/)
        v
src/.napl/src/rust/<module>/        the Rust crate the agent wrote
        |  gate: cargo test  (the rust target adapter's test command)
        v
attribution / ir / mapl / journal   derived after the tests pass; napl status clean
        |  locked 0444
        v
src/equivalence/                    the module's hand-written unit corpus, replayed
                                    against the generated crate
```

Step by step:

1. **Generate.** `napl gen rust` hands the prompt to a coding agent whose cwd is the
   module's crate directory. The agent scaffolds and writes the crate, then runs
   `cargo test`. On failure the test output is fed back and the agent retries (up to
   three attempts) before the gen fails loudly.
2. **Attribution gate.** After the tests pass, the toolchain maps every changed
   source line back to the prompt lines that caused it. Attribution is a hard gate,
   retried up to three attempts with progressively stricter instructions; if it
   cannot produce a valid mapping the gen fails for that module and the files are
   left unlocked. Only an attributed module is locked.
3. **Lock.** The generated crate is made read-only (`0444`) and its content hashes
   are recorded. Editing a locked file out of band is drift, which `napl gen` and
   `napl status` both refuse.
4. **Workspace and deps.** The generated crates form a Cargo workspace under
   `src/.napl/src/rust/`. The toolchain writes and owns the virtual `[workspace]`
   root manifest, adding each module as a member before its `cargo test` runs. A
   module's `deps:` frontmatter is the single dependency declaration: it drives the
   path-deps in the generated crate's `Cargo.toml`, so a layer-_n_ crate composes on
   the generated layer-`<n>` crates by path, never on a hand-written body. A gen-time
   gate rejects a generated `Cargo.toml` that path-deps a sibling member crate not
   listed in `deps:`.

A module that the current generator plus prompt cannot reproduce under its
equivalence gate stays hand-written and is recorded on an **escape-hatch list**,
which leaves that module only when its prompt drives a passing generation. The list
is the honest measure of how much of the toolchain is generated, and it is
currently empty: every module converged within its three-attempt budget.

The full per-module inventory (dependency layers, the generated `napl-cli` and
`napl-lsp` crates, and the escape-hatch list) is in
[`docs/src-map.md`](docs/src-map.md).

## Why the gate differs by crate

What can be proven from prompts differs by where a module sits, and this decides
how each module is gated.

- **`napl-core` is entirely pure.** No module under `napl-core/src/` touches
  `std::fs`, `std::process`, `std::io`, or `std::env`. It is deterministic
  data-in/data-out logic, which is exactly what a behavioral-equivalence gate can
  prove, so each generated `napl-core` module is gated by its own per-function unit
  corpus replayed from `src/equivalence/`.
- **`napl-cli` is I/O orchestration.** Its command handlers drive filesystems and
  subprocesses, so their observable contract is the conformance corpus, not
  per-function vectors. Each module still splits into a pure core the equivalence
  harness can gate and an I/O shell the conformance corpus pins; both now ship as
  generated crates re-exported behind unchanged call sites.
- **`napl-lsp` is a JSON-RPC server.** Every mixed module splits into a pure
  transform (generated, gated by the LSP integration suite) and a thin read shell
  that sequences filesystem reads and pure-render calls and stays hand-written.

Because a generated crate never depends on a hand-written body, a pure core that
cannot yet be reached without touching I/O is handed the seam it needs as an
injected function reference (a clock, an agent runner, an event source), keeping
the generated crate free of hand-written types while the shell supplies the real
behavior. A swap therefore preserves each module's public surface, so consuming
call sites and `main.rs` are untouched.

## The fixpoint

The toolchain regenerates itself when, for every non-escape-hatch module, code
generated from the prompt passes that module's hand-written unit-test corpus under
the shared equivalence harness. Byte-identity is not required and not sought; the
criterion is behavioral. Two independently written implementations of the same
prompt need only agree on every observable case.

The generator is never a single pure function the equivalence harness can replay.
Its essence is orchestrating a filesystem, subprocesses, and an LLM: spawning the
coding agent and the test command, running the LLM derivation loops for
attribution, IR, and the machine layer, and sequencing the reads and writes of the
journal, guard files, and workspace manifest. So the honest fixpoint is this: every
pure decision the generator makes is generated code, and the thin I/O shell that
sequences those decisions is the only hand-written part left. The shell converges
on that **irreducible I/O skeleton, not on zero hand-written code**, and that
skeleton, gated byte-for-byte by the 48-scenario **conformance corpus**, is the
fixpoint.

The demonstrated property is **stability under regeneration**: running the
generator against the existing generated source reproduces it unchanged
(`gen(src) = src`), which is exactly the mathematical definition of a fixed point.
It is not **from-scratch reconvergence**: a forced regeneration runs the agent
against the existing code, it does not delete then regenerate, so the toolchain has
not been shown to reconverge on a module built from nothing. And it is not a claim
of **zero hand-written code**: the permanent glue below stays hand-written by
design, and the fixpoint holds subject to it doing so.

## The permanent glue inventory

Every module body that merely duplicated a generated crate is deleted. What stays
hand-written is the permanent glue the generated crates require, by responsibility:

- **Binary entry and dispatch:** `napl-cli/src/main.rs` (the clap schema,
  `--version`, cwd resolution, dispatch) and `cmd_build.rs` (the deprecation notice).
- **Error seam:** `error.rs` (`CliError`/`CliResult` mapping at every generated-crate
  boundary). Generated crates speak `std` types; the adapter maps them to the
  caller's error shape.
- **Clock seam:** `clock.rs` (`now()` reads the wall clock or `NAPL_FIXED_NOW`; the
  wall-clock branch is inherently untestable, so it stays a hand-written seam).
- **napl-cli I/O shells:** `cmd_gen.rs`, `cmd_reconcile.rs`, `cmd_watch.rs`,
  `process.rs`, and `state.rs`. These sequence I/O, dispatch, the OS watcher, and
  inject the seams the generated pure crates require. They are glue by the same
  sequence-and-inject responsibility, so they are kept.
- **napl-core facades and bridges:** `lib.rs` (the public surface, aliased
  `pub use gen_X as X`), `schemas/mod.rs` (the schemas facade plus `SchemaError`),
  `extensions.rs` (a type-seam bridge), the schema bridging submodules
  (`frontmatter.rs`, `ir.rs`, `map.rs`, `lock.rs`, `ml.rs`, `attribution.rs`, each
  mapping a generated error enum onto `SchemaError`), and `scanner.rs` (a rename
  bridge, because consumers expect `scan_document` where the generated crate names
  the entry `scan`).
- **napl-lsp JSON-RPC server:** `backend.rs` (the `LanguageServer` impl and the
  JSON-RPC surface) plus the `hover.rs`, `navigation.rs`, and `diagnostics.rs` read
  shells, which sequence filesystem reads and pure-render calls, so they carry real
  logic and stay.
- **Test surfaces and build wiring:** the cross-check and integration harnesses, and
  all `Cargo.toml` manifests, workspace membership, and lockfiles.

The residual hand-written surface is this glue and nothing else. Everything else
under `rust/crates/` is now a generated crate under `src/.napl/src/rust/`, consumed
by path, with `lib.rs` and `schemas/mod.rs` aliasing the generated crates directly.
