# Gen provenance metrics

Date: 2026-07-26. Status: rev 1 (Fable-authored, unreviewed). Issue: #9.

## Goal

Record, for every model invocation the toolchain makes, what ran and what it cost: model id, token usage, estimated cost, wall-clock time. The data rides on the store rewrite's event objects and is retrievable for blame output and the site replay UI. Nothing here introduces a new record type.

## Shape

A single optional `provenance` object added to the kind-specific payload of the two event kinds that invoke a model:

- `gen` events: one `provenance` for the agent run.
- `derivation` events: one `provenance` for the derivation's model call.

Fields, all inside `provenance`:

- `model`: the exact model id string as reported by the engine invocation (e.g. `claude-opus-4-8`). Never inferred or normalized.
- `tokens`: `{input, output}` integers as reported by the engine. `cacheRead` and `cacheWrite` are included when the engine reports them, absent otherwise.
- `estimatedCostUsd`: decimal string (not float — canonical bytes must be stable), computed at record time from the pinned price table below. Absent when the model id is not in the table. This is a record of what we believed it cost at write time, not authority; historical events are never re-priced.
- `wallMs`: integer wall-clock milliseconds for the invocation, measured by the engine wrapper around the model call (not the whole transaction).
- `priceTableVersion`: integer, the version of the price table used, so a reader can tell which table produced `estimatedCostUsd`.

The whole `provenance` object is optional. Absence means the invocation predates this feature or the engine did not report usage; readers never fabricate values. A retried step (`outcome: retried`, attempt count > 1) records the SUM of tokens and wall time across attempts and the model of the final attempt; per-attempt breakdown is out of scope for v1.

`engine` at the event level stays what it is (the engine name); `provenance.model` is the finer-grained model id and may differ per event under the same engine.

## Price table

A pinned constant table inside the recording module's prompt: model id → `{inputPerMTokUsd, outputPerMTokUsd}` decimal strings, plus a `priceTableVersion` integer bumped on any change. Cache-read/write tokens price at the vendor's published cache rates when the table carries them, else fold into input rate. Unknown model → no `estimatedCostUsd`, tokens still recorded. The table is provenance data, not billing; drift from real pricing is acceptable and disclosed by `priceTableVersion`.

## Capture points

- The gen engine's agent-run wrapper (`process_run` / the gen command IO seam) already shells out to the claude CLI; it invokes with JSON result output and reads the `usage` block and model id from the CLI result. Wall time is measured around the spawn by the injected clock (the toolchain's clock is already injected for determinism; no direct `Date.now` in prompt-generated code).
- Derivation runners (IR, attribution, mapl) use the same wrapper, so they inherit capture for free; each derivation event carries its own `provenance`.
- An engine result missing usage (older CLI, non-claude engine) yields an event with no `provenance` object — never partial objects with fabricated zeros.

## Storage and identity

`provenance` is part of the event payload, hashed with the event like every other payload field. It is inherently nondeterministic (tokens and wall time vary run to run); this is fine because events are provenance records, not derived artifacts — two runs of the same gen were always distinct events. Nothing about module-state changes; dedup of content is unaffected.

## Read surfaces

- Reducer: no new query. `eventByOrdinal`, `eventGraph`, and `bundleSince` already return event payloads; `provenance` rides along. Legacy capability: legacy events never carry `provenance`; queries answer exactly with the field absent.
- `napl blame`: a provenance line per event when present (`model, tokens in/out, ~$cost, wall time`), omitted entirely when absent. Golden updates are sanctioned for this addition.
- Site replay UI: the fixture builder passes `provenance` through `eventGraph`; the replay panel renders it per step. Absent = not rendered, no placeholder.
- A `napl store stats` style aggregate (total tokens/cost per module, per batch) is a natural follow-up but OUT OF SCOPE for #9; the acceptance bar is record + retrieve.

## Sequencing

The event schema is being implemented now in the store rewrite. Ordering constraint: the schema slot must exist before the first modern `gen`/`derivation` events are written, which happens at the fixpoint regen-all after Phase C — migration writes only `legacy` events, which never carry `provenance`.

1. Amend the event-encoding prompt (`store_objects`, or wherever the event payload schema landed in Phase A) with the optional `provenance` slot + price table + tests: presence round-trip, absence round-trip, decimal cost formatting, unknown-model no-cost case. Regen.
2. Amend the capture seam (`process_run` / gen command IO) to read usage from the CLI JSON result and thread `provenance` into event construction. Regen.
3. Both amendments land BEFORE the fixpoint regen-all so regen-all itself is the first fully-metered wave.
4. Blame and site surfaces follow after rust-final; they read whatever is recorded and need no store change.

## Conformance

Provenance values are nondeterministic, so conformance scenarios inject fixed engine results (fixed usage block, fixed clock) and pin exact event bytes over those; live-run scenarios that cannot inject exclude `provenance` from byte comparison via the store-export manifest's existing selected-payload mechanism. One scenario each: present, absent, unknown-model (tokens without cost), retried-sum.

## Non-goals

- Re-pricing history, per-attempt token breakdown, aggregate dashboards, budget enforcement, non-claude engine adapters beyond "no usage → no provenance".
