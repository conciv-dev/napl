# S0 store field classification

Date: 2026-07-28. Status: S0 deliverable (freeze and characterize). Governing
spec: docs/specs/2026-07-27-deterministic-compiler-plan.md, rev 4. This document
discharges the S0 line item "classify store fields as semantic, provenance, or
legacy." It is a read-only characterization of the store as it exists today; it
proposes no edits and gates nothing. Its output feeds S1 (boundaries and
schemas) and S9 (retire legacy state).

## Method and scope

Every field below was read from a schema definition, not inferred. The sources
are the generated store crates under `src/*/*/src/lib.rs` (locked, 0444,
generated from the `.napl` prompts of the same name) and the on-disk store and
sidecar layout under `src/.napl/`. The persisted surfaces enumerated are:

- Content-addressed store objects (`src/.napl/store/objects/`), whose kinds and
  field shapes are defined in `store_hash` (`ObjectKind`), `store_tree`,
  `store_blocks`, and `store_objects`.
- Store pointer and coordination state (`src/.napl/store/HEAD`, `INSTALLED`,
  `locks/`, `markers/`, `attempts/`), whose records are defined in
  `store_txn_core`.
- Legacy root sidecars (`src/.napl/journal.jsonl`, `map.json`, `lock.json`,
  `attribution/`, `mapl/`, `ir/`, `prompts-at-gen/`), whose records are defined
  in `schemas_journal`, `schemas_map`, `schemas_lock`, `schemas_attribution`,
  `schemas_ml`, `schemas_ir`, and `schemas_frontmatter`.

## Classification definitions (from the spec)

- **Semantic**: content hashes, graph edges, ownership, placement, recorded
  surfaces, accepted transitions, and the derived machine layer the language
  computes itself. Provable from content alone. Never carries time, host, pid,
  provider, model, tokens, or cost. (State and provenance separation section.)
- **Provenance**: a fact that links to a semantic object by hash and is
  evidence-leveled. This is where time, host, provider, model, tokens, cost,
  retry counts, gate observations, and reported prompt-to-line claims belong.
  (Evidence levels, Telemetry, and reported-semantics sections.)
- **Legacy**: a field the first deterministic release will not carry forward as
  authoritative state, kept readable during the compatibility window. Either
  superseded by a named deterministic construct, or dropped outright.

A fourth practical category appears in the tables: **runtime/operational**
state (locks, crash-recovery markers). The spec excludes these from semantic
identity by construction (runtime exclusion; "process liveness, hostname, and
elapsed time never decide semantic recovery"). They are persisted, so they are
enumerated and classified, but they are neither hashed into semantic state nor
carried as provenance-of-record. Where the release keeps them (crash-safe
markers, runtime locks) they are marked as such; where it drops them they are
marked legacy.

## Content-addressed store objects

The object name is `SHA-256` over a typed envelope (`store_hash::envelope_bytes`,
header `napl <kind> v<HASH_FORMAT_VERSION> <len>`). Six kinds exist:
`ObjectKind::{Blob, BlockIndex, Tree, ModuleState, Event, Snapshot}`.

### Blob

| Field | Location | Class | Justification |
| --- | --- | --- | --- |
| payload bytes | `ObjectKind::Blob` envelope | semantic | Raw content addressed by its own hash: prompt bodies, generated file bytes, task bundles, diagnostic blobs, verbatim legacy journal lines. Content alone determines identity. |

Note: a blob is class-neutral storage. Some blobs hold semantic content
(prompt, generated file); some hold provenance or legacy payloads (a diagnostic
capture, a migrated journal line). The blob field itself is semantic; the
referrer decides what the bytes mean.

### Tree (`store_tree::Tree` / `TreeEntry`)

| Field | Location | Class | Justification |
| --- | --- | --- | --- |
| `entries` | `Tree` | semantic | The ordered directory listing: a placement and ownership fact. |
| `name` | `TreeEntry` | semantic | Owned output path component (placement). |
| `kind` | `TreeEntry` | semantic | file or dir; structural. |
| `hash` | `TreeEntry` | semantic | Content-addressed link to a child blob or tree (graph edge). |
| `mode` | `TreeEntry` | semantic | Unix mode of an owned output; affects installed bytes and ownership. |

### BlockIndex (`store_blocks::BlockIndex`)

The derived block structure of a prompt: atoms and sub-spans with byte and line
ranges, each addressed by content hash. This is the "derived machine layer
(structure, spans, regions the language computes itself)" the spec enforces as
semantic.

| Field | Location | Class | Justification |
| --- | --- | --- | --- |
| `segVersion` | `BlockIndex` | semantic | Segmentation schema version; a structural discriminator, deterministic per input. |
| `atoms` | `BlockIndex` | semantic | Derived atom list, deterministic from prompt content. |
| `subSpans` | `BlockIndex` | semantic | Derived sub-span list. |
| `atomIndex` | `AtomRecord` | semantic | Positional index within the derived structure. |
| `contentHash` | `AtomRecord`, `SubSpanRecord` | semantic | Content-addressed identity of the atom or sub-span text. |
| `byteStart`, `byteEnd` | `AtomRecord`, `SubSpanRecord` | semantic | Derived byte span over content. |
| `lineStart`, `lineEnd` | `AtomRecord`, `SubSpanRecord` | semantic | Derived line span over content. |
| `parentAtomIndex` | `SubSpanRecord` | semantic | Structural edge to the owning atom. |
| `subIndex` | `SubSpanRecord` | semantic | Positional index within the parent atom. |

### ModuleState (`store_objects::ModuleState` / `TargetArtifacts`)

One module's authoritative state. This is a semantic object, but two of its
links reach into the legacy machine layer (see hotspots H1, H2).

| Field | Location | Class | Justification / supersedes |
| --- | --- | --- | --- |
| `promptBlob` | `ModuleState` | semantic | Content hash of the module's prompt; the module's source identity. |
| `blockIndex` | `ModuleState` | semantic | Link to the derived block-index object. |
| `mapl` | `ModuleState` | legacy | Link to the module-level machine-layer document. Machine-layer writers are removed at S6; readable as reported evidence thereafter. Superseded by receipt and derivation paths. |
| `ir` | `ModuleState` | legacy | Link to the contract-level IR document. Same machine-layer removal at S6. Superseded by receipt and derivation paths. |
| `targets` (key) | `ModuleState` | semantic | Target name: placement and scope. |
| `generatedTree` | `TargetArtifacts` | semantic | Link to the target's generated output tree (owned output). |
| `attribution` | `TargetArtifacts` | legacy | Link to the reported prompt-to-line attribution sidecar. Reported layer, never enforceable; superseded by derived ancestry plus reported-layer claims. |

### Event (`store_objects::Event` and payload variants)

A per-module provenance step. The object is content-addressed and is intended
to become the causal history node, but today it mixes semantic transition
identity with time, provider, and cost fields (hotspots H3 through H8). Fields
are classified individually.

| Field | Location | Class | Justification / supersedes |
| --- | --- | --- | --- |
| `parents` | `Event` | semantic | Causal parent hashes; the history graph edges. |
| `module` | `Event` | semantic | Ownership: which module the step belongs to. |
| `target` | `Event` | semantic | Placement and scope of the step. |
| `ordinal` | `Event` | legacy | Global gen number allocated at commit: a scheduling order and display ordinal. The spec forbids scheduling order as semantic identity and demotes ordinals to display metadata. Superseded by causal event identity plus a non-semantic display ordinal. |
| `timestamp` | `Event` | provenance | Wall-clock time of the step. Never semantic; moves to a linked provenance object with an evidence level. |
| `engine` | `Event` | provenance | The engine (provider) identifier. Provider identity is provenance, never semantic. |
| `stateBefore` | `Event` | semantic | Transition base: link to a `ModuleState` (or unknown sentinel). |
| `stateAfter` | `Event` | semantic | Transition result: link to a `ModuleState` (or unknown sentinel). |
| `payload` (tag `kind`) | `Event` | semantic | The transition-kind discriminant. |
| `attemptId` | `Event` | provenance | Opaque attempt-marker token; operational recovery linkage, not content. |

Payload variant fields:

| Field | Location | Class | Justification / supersedes |
| --- | --- | --- | --- |
| `mode` | `GenFields` | semantic | full / incremental / force: how the transition was requested. |
| `outcome` | `GenFields` | semantic | ok / failed / interrupted: the transition outcome. |
| `attempts` | `GenFields` | provenance | Retry count; a harness scheduling observation. |
| `taskBundle` | `GenFields` | semantic | Content link to the gen task bundle blob. |
| `diagnostics` | `GenFields` | provenance | Links to gate/diagnostic blobs; harness observations. |
| `provenance` | `GenFields` | provenance | Embedded model-provenance record (see Provenance below). |
| `usage` | `GenFields` | provenance | Embedded per-attempt usage log (see AttemptUsage below). |
| `verdict` | `RewordFields` | semantic | The reword decision. |
| `batchId` | `RewordFields` | provenance | Batch grouping identifier; operational. |
| `bundle` | `RewordFields` | semantic | Content link to the reword bundle blob. |
| `driftSummary` | `ReconcileFields` | legacy | Reconcile is removed as a command (drift folds into diff/status). Reported drift text. |
| `amendmentBundle` | `ReconcileFields` | semantic | Content link to the amendment bundle blob. |
| `context` | `MoveFields` | semantic | Location-heal context; a placement transition fact. |
| `derivation` | `DerivationFields` | legacy | Names the machine-layer derivation (mapl / ir). Machine-layer derivations removed at S6. |
| `outcome` | `DerivationFields` | legacy | Outcome of a machine-layer derivation; same removal. |
| `attempts` | `DerivationFields` | provenance | Retry count of the derivation call. |
| `error` | `DerivationFields` | provenance | Reported error string of a failed derivation. |
| `diagnostic` | `DerivationFields` | provenance | Link to a diagnostic blob on failure. |
| `diagnostics` | `DerivationFields` | provenance | Links to diagnostic blobs. |
| `provenance` | `DerivationFields` | provenance | Embedded model-provenance record. |
| `noop` | `AuditFields` | semantic | Expected-no-op assertion result; a mapping-integrity fact. |
| `reason` | `RevertFields` | provenance | Reported free-text revert reason (evidence level reported). |
| `originalLine` | `LegacyFields` | legacy | Link to the blob holding a migrated journal line verbatim. The entire `legacy` payload kind exists only to carry pre-store history forward. |
| `classification` | `LegacyFields` | legacy | Migration fidelity of a migrated journal entry. |

Embedded provenance records (today inside `Event`, target state is a separate
linked provenance object):

| Field | Location | Class | Justification |
| --- | --- | --- | --- |
| `model` | `Provenance` | provenance | Model id reported by the engine. |
| `tokens` | `Provenance` | provenance | Reported token counts. |
| `estimatedCostUsd` | `Provenance` | provenance | Cost estimate string. |
| `wallMs` | `Provenance` | provenance | Wall-clock duration of the invocation. |
| `priceTableVersion` | `Provenance` | provenance | Pricing-table version that produced the estimate. |
| `input`, `output` | `TokenUsage` | provenance | Reported token counts. |
| `cacheRead`, `cacheWrite` | `TokenUsage` | provenance | Reported cache token counts (absent, never fabricated zero). |
| `attempt` | `AttemptUsage` | provenance | 1-based attempt index. |
| `outcome` | `AttemptUsage` | provenance | Per-attempt loop verdict. |
| `requestedModel` | `AttemptUsage` | provenance | Model requested after precedence resolution. |
| `resolvedModel` | `AttemptUsage` | provenance | Model the engine reported running. |
| `source` | `AttemptUsage` | provenance | Which layer supplied the model (cli-flag / frontmatter / lock). |
| `engine` | `AttemptUsage` | provenance | Coarse engine identifier. |
| `tokens` | `AttemptUsage` | provenance | Per-attempt token counts. |
| `costUsd` | `AttemptUsage` | provenance | Engine-reported cost string. |
| `durationMs` | `AttemptUsage` | provenance | Engine-reported duration. |
| `numTurns` | `AttemptUsage` | provenance | Engine-reported turn count. |

### Snapshot (`store_objects::Snapshot` / `RootEntry`)

One commit. Semantic object with one display-ordinal contaminant (hotspot H9).

| Field | Location | Class | Justification / supersedes |
| --- | --- | --- | --- |
| `parents` | `Snapshot` | semantic | Commit parent hashes (1, or 2 at a merge): history graph edges. |
| `seq` | `Snapshot` | legacy | Monotonic sequence number equal to the committed ordinal. The spec: the monotonic display ordinal is not semantic identity. Superseded by causal identity plus a non-semantic display ordinal. |
| `root` (key) | `Snapshot` | semantic | Module name: ownership. |
| `moduleState` | `RootEntry` | semantic | Link to the module's state object. |
| `eventHead` | `RootEntry` | semantic | Link to the module's event-head object. |

## Store pointer and coordination state

### Pointers

| Field | Location | Class | Justification |
| --- | --- | --- | --- |
| HEAD | `src/.napl/store/HEAD` | semantic | Pointer to the current head snapshot object. Pointer state per the footprint table. |
| INSTALLED | `src/.napl/store/INSTALLED` | semantic | Pointer to the snapshot whose outputs are materialized in the working tree; the install pointer. |

### Runtime lock (`store_txn_core::LockFile`, `src/.napl/store/locks/*.lock`)

| Field | Location | Class | Justification / supersedes |
| --- | --- | --- | --- |
| `host` | `LockFile` | runtime/operational (legacy as persisted state) | Holder host; runtime-exclusion only, never semantic. Not carried into semantic or provenance state. |
| `pid` | `LockFile` | runtime/operational | Holder pid; runtime exclusion. |
| `purpose` | `LockFile` | runtime/operational | The resource domain the lock covers. |
| `startTime` | `LockFile` | runtime/operational | Lock start time; runtime exclusion (elapsed time never decides recovery). |
| `token` | `LockFile` | runtime/operational | Opaque release token. |

The release keeps runtime locks (they are module-keyed or pointer-keyed under
the concurrency guarantee) but their fields are never semantic and never
provenance of record. As persisted content they carry forward nothing to the
deterministic state model.

### Crash-recovery markers (`store_txn_core`, `src/.napl/store/markers/`, `attempts/`)

Persisted transition evidence for deterministic recovery (S4 keeps crash-safe
markers). Not hashed into semantic identity; classified per field.

| Field | Location | Class | Justification |
| --- | --- | --- | --- |
| `domain` | `CommitMarker` | semantic (link) | The module domain the transaction owns (ownership). |
| `owner` | `CommitMarker` | runtime/operational | Owner token of the writer; operational, decides the pre-head window. |
| `snapshot` | `CommitMarker` | semantic (link) | The snapshot hash this marker commits. |
| `steps` | `CommitMarker` | semantic (derived) | The ordered install plan; a derived projection of the transition. |
| `op`, `path`, `hash`, `mode` | `InstallStep` | semantic (derived) | Install-plan step fields; derived owned-output placement and content links. |
| `attemptId` | `AttemptMarker` | runtime/operational | Opaque attempt token; recovery linkage. |
| `diagnostics` | `AttemptMarker` | provenance | Links to diagnostic blobs collected for the attempt. |
| `module` | `AttemptMarker` | semantic (link) | The module the attempt ran for (ownership). |
| `operation` | `AttemptMarker` | runtime/operational | The operation name. |
| `state` | `AttemptMarker` | runtime/operational | inFlight / completed; runtime status. |
| `target` | `AttemptMarker` | semantic (link) | The target the attempt ran for (placement). |

## Legacy root sidecars

These predate the content-addressed store and are superseded by store objects.
The spec keeps them readable through the compatibility window and removes the
writers at S6 and S9. Every field in each is legacy; the supersede target is
named per record.

### journal.jsonl (`schemas_journal`)

Superseded by `Event` objects plus `Tree`/`Blob` content. Contains a
`timestamp` (a provenance-class value) but the entire record is legacy.

| Field | Location | Class | Supersedes |
| --- | --- | --- | --- |
| `gen` | `JournalEntry` | legacy | Event `ordinal` (demoted to display). |
| `timestamp` | `JournalEntry` | legacy | Event provenance object timestamp. |
| `module` | `JournalEntry` | legacy | Event `module`. |
| `target` | `JournalEntry` | legacy | Event `target`. |
| `promptHash` | `JournalEntry` | legacy | `ModuleState.promptBlob`. |
| `promptDiff` | `JournalEntry` | legacy | Derived diff over prompt blobs. |
| `mode` | `JournalEntry` | legacy | `GenFields.mode`. |
| `files` | `JournalEntry` | legacy | `Tree` entries. |
| `path` | `JournalFile` | legacy | `TreeEntry.name`. |
| `patch` | `JournalFile` | legacy | Derived ancestry (canonical patch replay). |
| `hashBefore` | `JournalFile` | legacy | Prior `TreeEntry.hash`. |
| `hashAfter` | `JournalFile` | legacy | `TreeEntry.hash`. |

### map.json (`schemas_map`, `version: 2`)

Superseded by `Snapshot.root` plus `ModuleState` plus generated `Tree`.

| Field | Location | Class | Supersedes |
| --- | --- | --- | --- |
| `version` | `NaplMap` | legacy | Store `HASH_FORMAT_VERSION` and object envelope. |
| `prompts` | `NaplMap` | legacy | `Snapshot.root`. |
| `module` | `PromptRecord` | legacy | `Snapshot.root` key. |
| `promptHash` | `PromptRecord` | legacy | `ModuleState.promptBlob`. |
| `declaredTargets` | `PromptRecord` | legacy | `ModuleState.targets` keys plus frontmatter. |
| `targets` | `PromptRecord` | legacy | `ModuleState.targets`. |
| `promptHashAtGen` | `PromptTargetRecord` | legacy | Event chain (the prompt blob at each transition). |
| `files` | `PromptTargetRecord` | legacy | `TargetArtifacts.generatedTree`. |
| `unattributed` | `PromptTargetRecord` | legacy | Derived ownership (unattributed output is a derived-integrity finding). |
| `files` | `NaplMap` | legacy | Reverse index derivable from `Tree`. |
| `target` | `FileRecord` | legacy | `TreeEntry` under a target tree. |
| `hash` | `FileRecord` | legacy | `TreeEntry.hash`. |
| `prompts` | `FileRecord` | legacy | Derived reverse ownership index. |

### lock.json (`schemas_lock`)

Semantic configuration. The spec's Configuration section removes default model,
check model, backend, and agent configuration outright.

| Field | Location | Class | Supersedes / disposition |
| --- | --- | --- | --- |
| `model` | `HlLock` | legacy | Dropped: model selection leaves the language (hard invariant). |
| `backend` | `HlLock` | legacy | Dropped: backend selection leaves the language. |
| `checkModel` | `HlLock` | legacy | Dropped: check-model selection leaves the language. |
| `promptAliases` | `HlLock` | legacy | Superseded: relocated to deterministic discovery / target configuration (extension aliases are placement, not execution). |
| `agent` (`preset`, `command`) | `HlLock` | legacy | Dropped: agent preset and custom agent command leave the language. |

### attribution/*.yaml (`schemas_attribution`, also referenced by `TargetArtifacts.attribution`)

Reported-layer prompt-to-line correspondence plus per-module telemetry. Kept
readable as reported evidence; never enforceable.

| Field | Location | Class | Disposition |
| --- | --- | --- | --- |
| `module` | `Attribution` | legacy | `ModuleState` key. |
| `target` | `Attribution` | legacy | `TargetArtifacts` key. |
| `entries` | `Attribution` | legacy (reported) | Reported prompt-region-to-line claims; three reviewers confirmed these cannot be derived. Survive only as reported-layer labeled diagnostics. |
| `promptLines`, `file`, `lines`, `note` | `AttributionEntry` | legacy (reported) | Same: reported correspondence and a free-text note. |
| `generatedBy` and its fields | `GeneratedBy` | legacy (provenance) | `requestedModel`, `resolvedModel`, `source`, `engine`, `attempts`, `inputTokens`, `outputTokens`, `cacheReadTokens`, `cacheWriteTokens`, `costUsd`, `durationMs`, `numTurns`, `timestamp`: telemetry, superseded by the `Provenance` / `AttemptUsage` provenance records on events. |

### mapl/*.mapl and the ML schema (`schemas_ml`)

Machine-layer diagnostics document referenced by `ModuleState.mapl`.

| Field | Location | Class | Disposition |
| --- | --- | --- | --- |
| `module`, `target` | `Ml` | legacy | `ModuleState` / `TargetArtifacts` keys. |
| `entries` | `Ml` | legacy (reported) | Machine-layer notes; reported evidence after S6. |
| `promptLines`, `kind`, `message`, `reasoning`, `suggestion` | `MlEntry` | legacy (reported) | Reported machine-layer content; removed as a writer at S6, readable thereafter. |

### ir/* and the IR schema (`schemas_ir`)

Contract-level IR document referenced by `ModuleState.ir`.

| Field | Location | Class | Disposition |
| --- | --- | --- | --- |
| `module`, `deps` | `Ir` | legacy | Superseded by frontmatter `deps` and the closure manifest. |
| `types`, `functions`, `tests` | `Ir` | legacy | Machine-layer contract; removed as a writer at S6. |
| `name`, `description` | `IrType` | legacy | Same. |
| `name`, `signature`, `behavior` | `IrFunction` | legacy | Same. |
| `name`, `given`, `expect` | `IrTest` | legacy | Same. |

### prompts-at-gen/*.md

| Field | Location | Class | Supersedes |
| --- | --- | --- | --- |
| verbatim prompt copy | `src/.napl/prompts-at-gen/` | legacy | `ModuleState.promptBlob` (the prompt at each transition is content-addressed in the store). |

## Hotspot summary: fields that mix classes

A hotspot is a field that today lives inside a content-addressed semantic object
(one whose hash is or becomes a semantic identity) while carrying a value the
spec assigns to a different class, or an ordinal/scheduling value the spec bars
from semantic identity. These are the S1 (schema separation) and S9 (retire
legacy state) migration targets. The store object model comment already flags
the intent ("operational metadata is never hashed into semantic state; it is
provenance linked by hash"), so every hotspot below is a gap against that stated
goal.

| ID | Field | Object (hashed) | Mixed-in class | Why it is a hotspot | Target resolution |
| --- | --- | --- | --- | --- | --- |
| H1 | `mapl` | `ModuleState` | legacy (machine layer) | A semantic module-state object links to a machine-layer document that S6 stops writing. | Move machine-layer to derivation paths; drop the link from semantic state. |
| H2 | `ir` | `ModuleState` | legacy (machine layer) | Same: contract IR link inside semantic state. | Same as H1. |
| H3 | `attribution` (via `TargetArtifacts`) | `ModuleState` | legacy (reported) | Reported-layer attribution linked from semantic state; reported claims must never be load-bearing. | Move to a separate reported-evidence object linked by hash. |
| H4 | `timestamp` | `Event` | provenance (time) | A wall-clock time is hashed into the event's content identity, so identical transitions at different times get different identities. Violates state/provenance separation and determinism rule 4. | Split a linked provenance object; event identity becomes causal (content plus parents) only. |
| H5 | `engine` | `Event` | provenance (provider) | Provider identity hashed into event identity. | Same as H4. |
| H6 | `provenance` (`model`, `tokens`, `estimatedCostUsd`, `wallMs`, `priceTableVersion`) | `Event` (Gen, Derivation) | provenance (model, tokens, cost, time) | Model, token, and cost values embedded in the hashed event. Same transition with different telemetry would today hash differently (gate 14 requires it not to). | Extract to a linked provenance object; event carries only a hash link. |
| H7 | `usage` (`AttemptUsage[]`) | `Event` (Gen) | provenance (model, tokens, cost, time) | Per-attempt model/token/cost/duration log embedded in the hashed event. | Same as H6. |
| H8 | `attemptId` | `Event` | runtime/operational | An operational recovery token inside the hashed event. | Keep in the marker layer; link, do not embed. |
| H9 | `ordinal` | `Event` | legacy (scheduling order / display) | The commit-allocated gen number is hashed into event identity; scheduling order is barred from semantic identity and the ordinal is display-only. | Demote to non-semantic display metadata; keep out of the causal hash. |
| H10 | `seq` | `Snapshot` | legacy (display ordinal) | The monotonic sequence number is hashed into snapshot identity; the spec says the monotonic ordinal is not semantic identity. | Demote to non-semantic display metadata. |
| H11 | `attempts`, `diagnostics` | `Event` (Gen) | provenance (retry, gate observation) | Retry count and gate/diagnostic links embedded in the hashed event. | Move to the linked provenance object. |
| H12 | `attempts`, `error`, `diagnostic`, `diagnostics` | `Event` (Derivation) | provenance | Same for the derivation payload. | Same as H11. |
| H13 | `batchId` | `Event` (Reword) | runtime/operational | Batch grouping id embedded in the hashed event. | Move to provenance / marker linkage. |
| H14 | `reason`, `driftSummary` | `Event` (Revert, Reconcile) | provenance (reported) | Reported free-text hashed into event identity. | Move to linked reported evidence. |

The single largest cluster is the `Event` object (H4 through H9, H11 through
H14): today it is one flat record carrying causal identity, transition
semantics, time, provider, model, tokens, cost, retry counts, and a display
ordinal all in the bytes that produce its content hash. The deterministic model
requires the event's causal identity to be `H(content hash + sorted parents)`
over semantic fields only, with everything time-, provider-, model-, cost-, and
schedule-shaped moved to separate provenance objects linked by hash. That split
is the core S1 schema deliverable and the core S9 retirement.

## Field counts

Counting each named persisted field once at its point of definition (map keys
counted as one field; embedded provenance records counted by their leaf fields):

- Semantic: 44 fields.
  - Blob payload 1; Tree 5; BlockIndex 11; ModuleState semantic subset 4
    (`promptBlob`, `blockIndex`, `targets` key, `generatedTree`); Event
    semantic subset 6 (`parents`, `module`, `target`, `stateBefore`,
    `stateAfter`, `payload`); Event payload semantic 9 (`GenFields.mode`,
    `GenFields.outcome`, `GenFields.taskBundle`, `RewordFields.verdict`,
    `RewordFields.bundle`, `ReconcileFields.amendmentBundle`,
    `MoveFields.context`, `AuditFields.noop`); Snapshot semantic 4 (`parents`,
    `root` key, `moduleState`, `eventHead`); pointers 2 (HEAD, INSTALLED);
    marker semantic-link subset 3 (`CommitMarker.domain`, `.snapshot`,
    `AttemptMarker.module`/`.target`). (The marker install-plan step fields
    `steps`/`op`/`path`/`hash`/`mode` are derived-projection semantic and add
    to the semantic tally where a reader counts them.)
- Provenance: 27 fields.
  - Event `timestamp`, `engine`; Gen `attempts`, `diagnostics`; Derivation
    `attempts`, `error`, `diagnostic`, `diagnostics`; Reword `batchId`; Revert
    `reason`; Provenance 5 (`model`, `tokens`, `estimatedCostUsd`, `wallMs`,
    `priceTableVersion`); TokenUsage 4; AttemptUsage 10; AttemptMarker
    `diagnostics`.
- Legacy: 51 fields.
  - ModuleState legacy subset 3 (`mapl`, `ir`, `attribution`); Event `ordinal`;
    Reconcile `driftSummary`; Derivation `derivation`, `outcome`; LegacyFields
    2; Snapshot `seq`; journal 12; map 13; lock 8 (`model`, `backend`,
    `checkModel`, `promptAliases`, `agent.preset`, `agent.command`, plus the two
    container keys); attribution sidecar reported and telemetry fields, ml
    sidecar fields, ir sidecar fields, and prompts-at-gen counted at the record
    level (each sidecar is legacy in whole; leaf-field expansion pushes the
    legacy tally well past 51, so 51 is the conservative record-and-key count).
- Runtime/operational (outside the three-way content taxonomy, persisted): 10
  fields. LockFile 5 (`host`, `pid`, `purpose`, `startTime`, `token`);
  CommitMarker `owner`; AttemptMarker `attemptId`, `operation`, `state`.

Counts are class assignments, not a byte census; the legacy sidecar tables
expand to more leaf fields than the record-level total shown, and the exact
number depends on whether reported sidecar leaves are counted individually. The
per-table rows above are the authoritative enumeration.

## Items classified with a caveat

- **Marker records** (`CommitMarker`, `AttemptMarker`) are persisted and are
  kept by the release as crash-safe recovery evidence, but the spec does not
  give them a single class: their fields split across semantic links, provenance
  links, and runtime status. They are classified per field above rather than as
  a unit. Confidence: high on the per-field split; medium on whether the release
  keeps every field (the recovery format is an S4 design detail not yet frozen).
- **`promptAliases`** in `lock.json` is the one legacy config key that is
  placement, not execution, so unlike `model`/`backend`/`agent` it is superseded
  (relocated to deterministic discovery configuration) rather than dropped. The
  spec's Configuration section is explicit about the dropped keys but does not
  name `promptAliases`; its relocation is the reasonable reading of "target
  configuration keeps deterministic output description only." Confidence: medium.
- **`MoveFields.context`** and **`RewordFields.verdict`** are free-ish strings
  inside a hashed event that I classified semantic because they record the
  transition's decision rather than time/provider/cost. If the reword verdict
  turns out to be a reported agent judgment rather than a derived decision, it
  would move to provenance. Confidence: medium; the reword and move paths are
  legacy-adjacent (reconcile is being removed) and their exact retention is not
  pinned in rev 4.
- **`store_txn_core::InstallStep`** fields inside `CommitMarker.steps` are a
  derived projection (the install plan), which the spec treats as derived and
  never conflict-bearing. I classified them semantic (derived) rather than
  giving them their own class. Confidence: high on the derived nature, medium on
  the counting convention.

No field was left unclassified. The only genuine ambiguities are the retention
and evidence level of a handful of legacy-adjacent event payload fields
(`verdict`, `context`, `driftSummary`, `reason`), which rev 4 does not pin
because the commands that write them (`reword`, `reconcile`) are being removed
or folded; these are called out above rather than guessed.
