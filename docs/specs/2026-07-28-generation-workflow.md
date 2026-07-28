# Generation workflow

Date: 2026-07-28. Status: draft for maintainer review; approval required
before S6, since this document replaces the loop `napl gen` embedded.
Maintainer ruling, 2026-07-28: there is no harness product. The user invokes
the language from whatever agent session they already run (Claude Code,
Codex, anything else); this document is the workflow those sessions follow.
Nothing in it adds requirements to the language.

## The loop

Per module wave from `napl compile <target>`:

1. Read the artifact slice. It is the entire generation context: normalized
   source, direct dependency surfaces, placement and allowed-output
   constraints including the surface grammar, the owned-output base,
   diagnostics, wave position, receipt requirements. Nothing outside the
   slice and the repo's own instruction files enters the prompt.
2. Generate the candidate tree.
3. Run the inferred gates (below) against the candidate. Record each as a
   witnessed observation: command, argv, exit status, duration, bounded
   output digest, bound to the exact candidate tree hash. Output the
   session did not itself produce can never bind to exact bytes and stays
   reported.
4. Assemble the receipt: sliceHash, inputKey, baseStateKey, base workspace
   and store snapshot hashes, candidate tree hash, output manifest, then
   usage and the gate observations. The receipt schema is S1 public data.
5. `napl commit --receipt <file> --candidate <dir>`.
6. Handle the outcome. `stale-input` or `base-output-changed`: recompile
   and regenerate. `write-conflict`: surface to the operator.
   `lock-contended`: retry with backoff. Terminal outcomes (invalid
   candidate or receipt, mapping-integrity, resource-limit, unsupported
   version, store-integrity, io-error) never retry unchanged.

Parallel width is safe by the language's parallelism invariant; how much to
use is the session's choice.

## Gate inference

The project's own tool configuration names the gates: Cargo.toml implies
cargo test and clippy; tsconfig.json implies tsc --noEmit even under Vite
(which does not typecheck); a vitest config implies vitest run. Explicit
user configuration overrides inference.

## Recommended defaults

Require green gates before commit. Run the #41 score gates (clippy-max,
fallow) as the quality bar. Both are session policy: the language records
observations and never enforces them.

## Bootstrap obligation (S5, gate 26)

A user-invoked session following this workflow regenerates modules of the
deterministic core end to end, recorded surfaces unchanged, the compiler
binary rebuilding from the result, and the parallel proof re-run through
the new path, before S6 removes `gen`.

## Parallel sessions on one crate

The store supports concurrent module work, including modules sharing a
crate: semantic write sets are per module, shared entry files and the
workspace manifest are derived projections owned by nobody, and a commit
against a moved head with disjoint footprints rebases and installs.
Genuine overlap returns write-conflict rather than corrupting anything.

The convention that makes this safe in practice: each session builds its
candidate in its own staging directory, never in a shared checkout of the
crate. Candidates are plain directories handed to `napl commit`; the
working tree of the repository is nobody's scratch space. Wave order
still applies: a module whose dependency's surface is about to change
should commit after it or expect stale-input.

## Open maintainer decisions

1. Whether `napl receipt check` (validating a draft receipt against a
   candidate before commit) ships as language plumbing in S4 or waits for
   S5 evidence of need.
2. Where the canonical copy of this workflow lives for agents: AGENTS.md
   section, a dedicated skill, or both.
