# formatter: / linter: frontmatter

Date: 2026-07-26. Status: rev 1 (Fable-authored, unreviewed). Issue: #12. Resolves the three open design questions the issue names: transaction placement, failure semantics, conformance pinning.

## Goal

Per-module, per-target tool lists declared in frontmatter, run on generated output inside the gen transaction, so installed artifacts are always formatted/linted and the journal/hash chain records only post-tool bytes.

## Frontmatter shape

Per target, two optional ordered lists:

```yaml
targets:
  rust:
    formatter: [oxfmt]
    linter: [oxlint]
```

Entries are tool NAMES, not commands — no argv, no shell. Each name must resolve in the tool registry (below); an undeclared name is a frontmatter validation error at parse time. Empty/absent lists mean the stage is skipped. Order within a list is execution order.

## Tool registry and pinning (fail-closed)

`lock.json` gains `"tools": {"<name>": {"version": "<exact>", "invocation": "format" | "lint"}}`, strict-parsed. The registry is the single source of how a name becomes an invocation: the toolchain knows each supported tool's binary resolution (repo package manager first, then PATH) and its fixed argument form (format-in-place on a file list / lint with machine-readable diagnostics). v1 supports a small closed set (`oxfmt`, `oxlint`, `prettier`); adding a tool is a toolchain change, not user config.

Pre-flight, before any attempt runs: resolve every declared tool, run its version probe, and compare against the pinned version exactly. Any miss — tool absent, version mismatch, registry entry missing — fails the gen BEFORE the agent is invoked, with a message naming the tool and both versions. This consumes no attempt: environment errors are never the agent's fault. No auto-install, no version ranges.

## Transaction placement

Inside the existing per-attempt loop, on the staged workspace (the copy-based hermetic staging dir — tools never touch the live tree):

1. Agent writes files.
2. **Formatters run**, in declared order, over the module's generated files for the target.
3. In-gen test gate runs — on FORMATTED bytes, so tests certify exactly what will install.
4. **Linters run**, in declared order.
5. Derivations (IR, attribution, mapl) — on formatted bytes, so attribution line ranges match installed bytes.
6. Doc-comment injection (when enabled) runs AFTER formatting. Injected content is contiguous comment runs whose format the injector controls; formatters do not run again post-injection. If a pinned formatter is later found to disturb injector output shape, that tool/injection combination is declared unsupported rather than reordering the pipeline.
7. Hashing, journal patch, install: all downstream consumers see only post-tool bytes. Journal `hash_after`, map hashes, and locks record formatted output; there is no pre-format byte record.

No-op discipline is preserved: unchanged prompt + unchanged agent output + pinned tool ⇒ identical formatted bytes ⇒ no patch. This requires formatter determinism, which version pinning provides; a per-tool idempotency conformance scenario (`format(format(x)) == format(x)`) guards the assumption.

## Failure semantics

- **Formatter failure** (nonzero exit, crash, output not parseable as success): fails the ATTEMPT. stderr/diagnostics are fed back to the agent in the pinned-error retry form (the same family as the test gate and the doc-comment validation gate), since the dominant cause is invalid agent output. Retries share MAX_ATTEMPTS; exhaustion fails the gen with files unlocked.
- **Linter failure** (any diagnostic at error severity): fails the ATTEMPT identically, diagnostics fed back — this is the feature's point: the agent fixes its own lint. Warning-severity diagnostics are recorded as a machine-layer `note` mapl entry and do not gate.
- **Tool infrastructure failure mid-run** (binary vanished between pre-flight and use, signal kill): fails the gen as an environment error, no attempt consumed beyond the current one, standard unlock-on-failure.
- A failed or exhausted gen never installs half-formatted output — staging discards are already the transaction's failure path; nothing new.

## Conformance pinning

Two layers, separating mechanism from tools:

1. **Mechanism scenarios** use a vendored deterministic fixture tool (a tiny script checked into the conformance corpus, registered in the scenario's lock.json under the same registry shape): format-changes-bytes-then-hashes, lint-error-fails-attempt-with-feedback, lint-warning-becomes-note, pre-flight version-mismatch refusal, empty-list skip, ordering of two formatters. These run everywhere, no external dependency.
2. **Real-tool scenarios** (one per supported registry tool): pinned-version idempotency and a small golden format. Environment-gated: they run where the pinned tool is installed and are part of the release gate, not every dev run.

Store-rewrite interplay: this feature slots into the rewritten transaction identically (stage → tools → gates → derivations → commit); the event's `gen` payload needs no new fields — tool failures surface through the existing outcome/diagnostic mechanism. Implementation is prompt-only per standing policy and queues behind the store campaign.

## Non-goals

- Arbitrary user commands in frontmatter (shell injection surface; closed registry instead), auto-install, version ranges, formatting `.napl` prompts themselves (that is `napl fmt`, issue #29), running tools outside the gen transaction (a standalone `napl fix` may reuse the registry later).
