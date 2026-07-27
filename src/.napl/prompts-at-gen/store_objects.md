# Store object model: strict serde types for module-state, event, and snapshot

This module defines the strict, canonical-JSON serde types for the three
provenance and state object kinds of the NAPL content-addressed store:
`module-state`, `event`, and `snapshot`. It defines the distinguished unknown
state sentinel that a state reference may hold, the full set of event kinds
including the migrated `legacy` kind, the non-advancing outcome rule that a
failed or interrupted step obeys, and the optional model-provenance record a gen
or derivation step carries together with the pinned price table that estimates
its cost. It is pure: no filesystem, no I/O, no clocks, no randomness. Bring in
`serde` and `serde_json`.

## Scope boundary: which object kinds live here

The store has six object kinds. This module owns the serde types for exactly
three of them, the provenance and state kinds: `module-state`, `event`, and
`snapshot`. The other three are out of scope here and are never redefined in this
crate:

- `blob` is raw payload bytes and has no typed payload struct; it is handled
  entirely by the `store_hash` layer.
- `block-index` is defined by the dedicated `store_blocks` module.
- `tree` is defined by the dedicated `store_tree` module.

Every reference this module makes to another object, whether a prompt blob, a
block index, a generated tree, an attribution document, a mapl document, an ir
document, a task bundle, a diagnostic, a prior event, a parent snapshot, or a
module-state, is a **content-addressed object name**: the sixty-four-character
lowercase hexadecimal SHA-256 hash string that `store_hash` produces. This module
never embeds another object's structure inline; it stores that object's hash. So
this module needs neither the block-index nor the tree payload types: a
module-state references them by hash.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and
owned by the toolchain, leave it alone. Create this module as its own member crate
in a subdirectory named `store_objects/`: `store_objects/Cargo.toml` (package name
`store_objects`) and `store_objects/src/lib.rs`. Touch nothing outside
`store_objects/`. Ensure `cargo test` passes from the workspace root before
finishing.

## Builds on the `store_hash` module of this workspace

This crate composes on the generated sibling crate **`store_hash`**
(`../store_hash`) for object naming, envelope framing, canonical JSON, and read
verification. Use its public API, do not reimplement its types or logic, and do
not depend on any hand-written crate. The items this module uses from it:

- `store_hash::ObjectKind`, the object-kind enum whose variants
  `ObjectKind::ModuleState`, `ObjectKind::Event`, and `ObjectKind::Snapshot` this
  module names its three kinds with; their wire tokens `module-state`, `event`,
  and `snapshot` come from `store_hash`, never re-spelled here.
- `store_hash::canonical_json(value: &serde_json::Value) -> Vec<u8>`, the
  canonical JSON encoder (sorted keys, compact, one trailing newline) that turns a
  serialized value into its canonical bytes.
- `store_hash::envelope_bytes(kind, payload) -> Vec<u8>` and
  `store_hash::object_name(kind, payload) -> String`, the typed envelope framing
  and the SHA-256 object name over those envelope bytes.
- `store_hash::verify_object(name, bytes) -> Result<VerifiedObject, VerifyError>`,
  the read verifier the round-trip tests pass a freshly built object through.

## Content hashes are plain strings

A content-addressed object name is carried as a `String` throughout this module,
matching the rest of the workspace, never a newtype. A well-formed object name is
sixty-four lowercase hexadecimal characters (`0` through `9`, `a` through `f`).
The validators below reject any hash-typed field whose string is not exactly that
shape. This module never computes a hash except by delegating to `store_hash`.

## The module-state kind

Expose a public struct `ModuleState` (deriving `Debug`, `Clone`, `PartialEq`,
`Eq`, `serde::Serialize`, and `serde::Deserialize`, with
`#[serde(deny_unknown_fields)]`), one module's authoritative state. Its prompt
side is target independent; its generated artifacts are per target. Public fields:

- `prompt_blob: String`, serde field name `promptBlob`. The prompt blob's hash;
  this is the module's prompt identity, the concept the rest of the toolchain
  calls the prompt hash.
- `block_index: String`, serde field name `blockIndex`. The block-index object's
  hash.
- `mapl: Option<String>`, serde field name `mapl`, skipped from serialization when
  `None`. The machine-layer document's hash. It sits at the module level, not per
  target (see the derivation-layout ruling below).
- `ir: Option<String>`, serde field name `ir`, skipped from serialization when
  `None`. The contract-level IR document's hash. It too sits at the module level,
  not per target (see the ruling below).
- `targets: std::collections::BTreeMap<String, TargetArtifacts>`, serde field name
  `targets`. The per-target artifacts, keyed by target name, always present even
  when empty (an empty map serializes as `{}`). A `BTreeMap` is used so the map's
  keys serialize in sorted order, matching the store's canonical ordering.

Expose a public struct `TargetArtifacts` (same derives, same
`#[serde(deny_unknown_fields)]`), the artifacts generated for one target. Public
fields:

- `generated_tree: String`, serde field name `generatedTree`. The generated
  directory tree object's hash for this target.
- `attribution: Option<String>`, serde field name `attribution`, skipped from
  serialization when `None`. The attribution document's hash for this target.

### The derivation-layout ruling that fixes mapl and ir at the module level

The current toolchain's generator (`cmd_gen_io`) writes every per-module
derivation document keyed by module name alone, with no target segment in the
path: the machine-layer document at `.napl/mapl/<module>.mapl`, the IR document at
`.napl/ir/<module>.yaml`, the attribution document at
`.napl/attribution/<module>.yaml`, and the prompt-at-gen body at
`.napl/prompts-at-gen/<module>.md`. There is exactly one mapl and one ir file per
module on disk, keyed per module, never per (module, target). The IR document
itself carries only a module field and no target field, confirming it is the
target-independent contract. Therefore, in this schema, both `mapl` and `ir` sit
at the module level of `ModuleState`, and the per-target `TargetArtifacts` record
carries only `generatedTree` and `attribution`. The machine-layer document does
carry an internal target field, yet its on-disk file is keyed per module, so the
store follows the writer's keying and holds one `mapl` hash per module.

### Validating a module-state

Expose `validate_module_state(value: serde_json::Value) -> Result<ModuleState,
StoreObjectError>`: deserialize the JSON value into a `ModuleState`, returning
`StoreObjectError::Malformed` (see below) on any deserialization failure (an
unknown field, a missing required field, a value of the wrong JSON type), then
apply these semantic checks, returning the first failure:

- `promptBlob`, `blockIndex`, a present `mapl`, a present `ir`, and, for every
  target record, its `generatedTree` and a present `attribution`, must each be a
  well-formed object name (sixty-four lowercase hex). Any that is not fails as
  `StoreObjectError::MalformedHash`.
- Every key of `targets` must be a non-empty string. An empty target key fails as
  `StoreObjectError::EmptyKey`.

## State references and the unknown sentinel

A step's state before and after is either a concrete module-state object name, or
the distinguished **unknown** sentinel that migrated legacy steps use when the
real state cannot be reconstructed. Expose a public enum `StateRef` (deriving
`Debug`, `Clone`, `PartialEq`, and `Eq`) with exactly two forms:

- `StateRef::State(String)`, a concrete module-state object name.
- `StateRef::Unknown`, the distinguished unknown state sentinel.

`StateRef` serializes and deserializes as a single JSON **string**, not an object:
`State(h)` is the bare hash string `h`, and `Unknown` is the exact literal string
`unknown`. On deserialization, the exact string `unknown` yields
`StateRef::Unknown` and any other string yields `StateRef::State` carrying that
string verbatim. This is unambiguous because a well-formed object name is
sixty-four lowercase hex and can never be the seven-letter word `unknown`.
Implement this string representation directly; do not derive the default enum
representation.

An event's state fields are each `Option<StateRef>`, so the three situations stay
distinct: `None` is an **absent** state (a derivation that legitimately has no
before-state, such as an unborn module), `Some(StateRef::Unknown)` is a legacy gap
whose state is unknown, and `Some(StateRef::State(h))` is a concrete state. Absent
is never conflated with unknown.

## The event kind

Expose a public struct `Event` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`,
`serde::Serialize`, and `serde::Deserialize`, with
`#[serde(deny_unknown_fields)]`), one provenance step for one module. Public
fields, in this shape:

- `parents: Vec<String>`, serde field name `parents`. The prior event hashes on
  this module's single linear chain; always present, an empty chain serializes as
  `[]`.
- `module: String`, serde field name `module`.
- `target: Option<String>`, serde field name `target`, skipped from serialization
  when `None`. Present only where the step is target scoped.
- `ordinal: u64`, serde field name `ordinal`. The global gen number, allocated at
  commit. It is a `u64`.
- `timestamp: String`, serde field name `timestamp`.
- `engine: String`, serde field name `engine`. The engine identifier; it may be
  the empty string on a migrated legacy event whose original entry named no
  engine.
- `state_before: Option<StateRef>`, serde field name `stateBefore`, skipped from
  serialization when `None`.
- `state_after: Option<StateRef>`, serde field name `stateAfter`, skipped from
  serialization when `None`.
- `payload: EventPayload`, serde field name `payload`. The kind-specific payload,
  described next.
- `attempt_id: Option<String>`, serde field name `attemptId`, skipped from
  serialization when `None`. The identifier of the attempt marker this event was
  recorded from, present on every event the transaction protocol publishes
  (whether a normal commit or a recovery-recorded interrupted event) so the
  idempotency guard can find whether an event already carries a given attempt id,
  and absent on a legacy or migrated event that names no attempt. It is an opaque
  short token such as `att-0001`, not a content hash, and is exempt from the hash
  check exactly like the diagnostics field below.

The `engine` field stays the coarse engine identifier and is never overloaded to
carry the finer model id. The finer model id lives inside a gen or derivation
step's `provenance` record (defined below) and may differ per event under the
same engine; `engine` and `provenance.model` are two separate observations and
neither is derived from the other.

### The kind-specific payload

Expose a public enum `EventPayload` (deriving `Debug`, `Clone`, `PartialEq`,
`Eq`, and `serde::Serialize`) carrying the kind discriminant and each kind's own
fields. On the wire it is serde's **adjacently tagged** shape, tag key `kind` and
content key `fields`, so it serializes as an object with exactly two keys: `kind`,
the wire token, and `fields`, the kind's data object.

The wrapper object is strict. On deserialization the payload object must carry
exactly the two keys `kind` and `fields` and nothing else; a payload object that
carries any third sibling key beside `kind` and `fields` is a deserialization
failure, surfacing through `validate_event` as `StoreObjectError::Malformed`.
Serde's default adjacently tagged deserializer does not give you this: it silently
ignores unknown sibling keys, and `#[serde(deny_unknown_fields)]` is not accepted
on an adjacently tagged enum and would not help. So implement the wrapper's
deserialization explicitly to enforce the strictness, for example a hand-written
`Deserialize` for `EventPayload` that reads the payload as a map, rejects any key
other than `kind` and `fields`, and then decodes the `fields` object under the
`kind` token. This wrapper-level strictness never weakens the per-`fields`
`#[serde(deny_unknown_fields)]`: both layers hold at once, the wrapper rejecting a
stray sibling key beside `kind` and `fields`, and each fields struct rejecting a
stray field inside its own `fields` object.

Each variant is a newtype wrapping a dedicated fields struct that itself derives
`Debug`, `Clone`, `PartialEq`, `Eq`, `serde::Serialize`, and `serde::Deserialize`
and carries `#[serde(deny_unknown_fields)]`, so an unknown field inside a
payload's `fields` object is rejected. The variants, their wire tokens, and their
fields structs:

- `EventPayload::Gen(GenFields)`, wire token `gen`.
- `EventPayload::Reword(RewordFields)`, wire token `reword`.
- `EventPayload::Reconcile(ReconcileFields)`, wire token `reconcile`.
- `EventPayload::Move(MoveFields)`, wire token `move`.
- `EventPayload::Derivation(DerivationFields)`, wire token `derivation`.
- `EventPayload::Audit(AuditFields)`, wire token `audit`.
- `EventPayload::Revert(RevertFields)`, wire token `revert`.
- `EventPayload::Legacy(LegacyFields)`, wire token `legacy`.

The fields structs, each `#[serde(deny_unknown_fields)]` and deriving `Debug`,
`Clone`, `PartialEq`, `Eq`, `Serialize`, `Deserialize`:

- `GenFields`: `mode: GenMode` (`mode`), `outcome: GenOutcome` (`outcome`),
  `attempts: u32` (`attempts`), `task_bundle: String` (`taskBundle`, the task
  bundle blob's hash), `diagnostics: Vec<String>` (`diagnostics`, the
  diagnostic references an interrupted or failed gen carried over from its attempt
  marker, defaulting to an empty vector when absent and skipped from serialization
  when empty), `provenance: Option<Provenance>` (`provenance`, skipped
  from serialization when `None`, the model-provenance record for the agent run,
  described below), and `usage: Vec<AttemptUsage>` (`usage`, the per-attempt usage
  log of this gen's coding-agent attempts, burned attempts included, defaulting to
  an empty vector when absent and skipped from serialization when empty, described
  under "The per-attempt usage log" below). See the diagnostics-field ruling below
  for the serialization of `diagnostics` and its deliberate exemption from the hash
  check, and the usage ruling below for the matching treatment of `usage`.
- `RewordFields`: `verdict: String` (`verdict`), `batch_id: String` (`batchId`),
  `bundle: String` (`bundle`, the bundle blob's hash).
- `ReconcileFields`: `drift_summary: String` (`driftSummary`), `amendment_bundle:
  String` (`amendmentBundle`, the amendment bundle blob's hash).
- `MoveFields`: `context: String` (`context`, the location-heal context).
- `DerivationFields`: `derivation: String` (`derivation`, which derivation, for
  example `mapl` or `ir`), `outcome: DerivationOutcome` (`outcome`), `attempts:
  u32` (`attempts`), `error: String` (`error`, defaulting to the empty string when
  absent), `diagnostic: Option<String>` (`diagnostic`, skipped when `None`, the
  diagnostic blob's hash on failure), `diagnostics: Vec<String>`
  (`diagnostics`, the diagnostic references an interrupted or failed derivation
  carried over from its attempt marker, defaulting to an empty vector when absent
  and skipped from serialization when empty), and `provenance: Option<Provenance>`
  (`provenance`, skipped from serialization when `None`, the model-provenance
  record for the derivation's model call, described below). This new plural
  `diagnostics` field sits alongside the pre-existing singular `diagnostic` field
  and never replaces it; the two are independent, and a derivation event may carry
  either, both, or neither. See the diagnostics-field ruling below.
- `AuditFields`: `noop: bool` (`noop`, the expected-no-op assertion result, true
  when the code-side bundle was empty).
- `RevertFields`: `reason: String` (`reason`, why the revert was made; the what is
  captured by the event's state fields).
- `LegacyFields`: `original_line: String` (`originalLine`, the hash of the blob
  holding the original journal line verbatim), `classification:
  LegacyClassification` (`classification`).

### The diagnostics-field ruling on GenFields and DerivationFields

The plural `diagnostics: Vec<String>` field added to both `GenFields` and
`DerivationFields` is an additive, backward-compatible superset field, and it obeys
exactly this contract:

- It carries `#[serde(default)]` so an event whose payload omits the `diagnostics`
  key deserializes to an empty vector, and `#[serde(skip_serializing_if =
  "Vec::is_empty")]` so an empty vector serializes to no key at all. An event that
  carries no diagnostics is therefore byte-identical, before and after this
  amendment, to the event it was: a `gen` payload of an ok gen serializes with
  exactly its four pre-existing keys `attempts`, `mode`, `outcome`, `taskBundle`
  and no `diagnostics` key, so every gen-event object name pinned before this
  amendment is unchanged. When the vector is non-empty it serializes as the JSON
  key `diagnostics` whose value is the array of its entries in order, sorted among
  the sibling `fields` keys by the canonical encoder like every other key.
- Its entries are free-form strings and are deliberately NOT subjected to the
  sixty-four-lowercase-hex object-name check that the singular `diagnostic` field
  and the other hash-typed fields undergo. A `diagnostics` entry is normally a
  diagnostic blob's hash carried verbatim from an attempt marker, but the
  transaction protocol also uses this list to preserve a verbatim operation token
  for an attempt whose operation is neither the agent run nor a derivation, and
  such a token is not a hash. Validation accepts any string in the list, so no data
  is lost and the conversion of an interrupted attempt never fails on a
  non-hash-shaped diagnostics entry. This exemption is confined to the plural
  `diagnostics` list on these two payloads and to the event-level `attemptId`; it
  never weakens the hash check on the singular `diagnostic`, on `taskBundle`, or on
  any other hash-typed field, each of which is still validated exactly as before.

The pre-existing singular `diagnostic: Option<String>` field of `DerivationFields`
is unchanged by this amendment: its wire name, its skip-when-`None` serialization,
and its hash check all stay exactly as they were. Unifying the singular and plural
diagnostic fields is intentionally deferred; both coexist, independent, until a
later cleanup pass reconciles them.

Only the `Gen` and `Derivation` fields structs carry a `provenance` field, because
only those two step kinds invoke a model. The other six kinds carry no provenance
and gain no such field. Adding `provenance` as a known optional field to
`GenFields` and `DerivationFields` never weakens their
`#[serde(deny_unknown_fields)]`: a field named anything other than the listed
fields, `provenance` included, is still rejected.

### Model provenance on a gen or derivation step

Expose a public struct `Provenance` (deriving `Debug`, `Clone`, `PartialEq`,
`Eq`, `serde::Serialize`, and `serde::Deserialize`, with
`#[serde(deny_unknown_fields)]`), the record of what a single model invocation ran
and what we believed it cost at write time. It is optional on a gen or derivation
step: its absence means the invocation predates this feature or the engine
reported no usage, and a reader never fabricates any of its values. Public fields:

- `model: String`, serde field name `model`. The exact model id string as reported
  by the engine invocation, for example `claude-opus-4-8`. It is recorded verbatim
  and is never inferred, normalized, or synthesized from the coarse engine name.
- `tokens: TokenUsage`, serde field name `tokens`. The token counts the engine
  reported, described next.
- `estimated_cost_usd: Option<String>`, serde field name `estimatedCostUsd`,
  skipped from serialization when `None`. A decimal cost string in US dollars,
  computed at write time from the pinned price table below over `tokens`. It is a
  decimal **string**, never a floating-point number, so an event's canonical bytes
  stay stable. It is `None` exactly when `model` is not in the price table. This is
  a record of what we believed the invocation cost when the event was written, not
  a billing authority; historical events are never re-priced.
- `wall_ms: u64`, serde field name `wallMs`. The wall-clock milliseconds the model
  invocation took, as measured by the engine wrapper around the model call. It is a
  `u64`.
- `price_table_version: u32`, serde field name `priceTableVersion`. The version of
  the price table that produced (or, for an unknown model, failed to produce)
  `estimatedCostUsd`, so a reader can tell which table was consulted. It is always
  present when a `Provenance` is present, whether or not a cost was produced.

Expose a public struct `TokenUsage` (same derives, same
`#[serde(deny_unknown_fields)]`), the reported token counts of one invocation.
Public fields:

- `input: u64`, serde field name `input`. Input tokens reported by the engine.
- `output: u64`, serde field name `output`. Output tokens reported by the engine.
- `cache_read: Option<u64>`, serde field name `cacheRead`, skipped from
  serialization when `None`. Cache-read tokens, present only when the engine
  reports them, absent otherwise; never a fabricated zero standing in for an
  unreported count.
- `cache_write: Option<u64>`, serde field name `cacheWrite`, skipped from
  serialization when `None`. Cache-write tokens, present only when the engine
  reports them, absent otherwise; never a fabricated zero.

A `Provenance` carries no hash-typed field, so `validate_event` gains no new
hash check for it, and the schema adds no new `StoreObjectError` variant. The
provenance record is written only by the engine capture seam, which is the layer
that guarantees `model` is a real reported id; on the read side a present
`Provenance` deserializes and round-trips exactly as written, and its only
strictness is the `#[serde(deny_unknown_fields)]` on `Provenance` and on
`TokenUsage`, so a stray key inside either object is rejected as
`StoreObjectError::Malformed` through the normal deserialization path.

### The pinned price table and cost estimation

This module owns the price table and the pure cost estimator; the capture seam
consults them through this module rather than carrying its own copy, so the prices
and the estimation arithmetic live in exactly one place.

Expose a public constant `PRICE_TABLE_VERSION: u32` equal to `1`. Bump it on any
change to the table's contents or shape; a reader compares it against a
provenance record's `priceTableVersion` to know which table produced a cost.

Hold the table as a private constant mapping a model id to its two prices, each a
rate in US dollars per one million tokens. Store each rate not as a float but as
an integer count of **micro-dollars per million tokens** (the dollar rate times
one million), so all cost arithmetic is exact integer arithmetic with no floating
point anywhere. The entries of version `1`, model id then input rate then output
rate in US dollars per million tokens:

- `claude-opus-4-8`: input `15`, output `75`. Stored as input micros `15000000`,
  output micros `75000000`.
- `claude-sonnet-4-5`: input `3`, output `15`. Stored as input micros `3000000`,
  output micros `15000000`.
- `claude-haiku-4-5`: input `1`, output `5`. Stored as input micros `1000000`,
  output micros `5000000`.

The table carries no separate cache-read or cache-write rates in version `1`, so
by the folding rule below, cache-read and cache-write tokens are priced at the
model's input rate. These prices are provenance estimates, not billing authority;
drift from a vendor's real pricing is acceptable and is disclosed by
`PRICE_TABLE_VERSION`.

Expose the pure estimator `estimate_cost(model: &str, tokens: &TokenUsage) ->
Option<String>`:

- Look the `model` up in the table. If it is absent, return `None`: an unknown
  model gets no cost, though its tokens are still recorded on the provenance.
- Otherwise compute, using integer arithmetic wide enough not to overflow (compute
  in `u128`), the total in dollar-scaled integer units:

      billable_input = input + cache_read.unwrap_or(0) + cache_write.unwrap_or(0)
      n = billable_input * input_micros + output * output_micros

  where `input_micros` and `output_micros` are this model's stored rates. This is
  the folding rule: absent a dedicated cache rate, cache-read and cache-write
  tokens join the plain input tokens and are priced at the input rate.

- The exact cost in dollars is `n` divided by `1_000_000_000_000` (one million,
  for the per-million-token rate, times one million, for the micro-dollar rate
  scaling), which is always an exact terminating decimal because the divisor is a
  power of ten. Render it to a canonical decimal string with no floating point:

  - Let `whole = n / 1_000_000_000_000` and `frac = n % 1_000_000_000_000` by
    integer division and remainder.
  - If `frac` is zero, the string is `whole` rendered as a decimal integer, with
    no decimal point and no fractional digits: for example `0`, or `18`.
  - Otherwise render `frac` as exactly twelve digits, zero-padded on the left, then
    strip its trailing zeros, and the string is `whole`, a `.`, then those
    remaining fractional digits: for example `0.0525`, or `0.084`.

  Return `Some` of that string.

Expose a public constructor `provenance_from_usage(model: String, tokens:
TokenUsage, wall_ms: u64) -> Provenance` that the capture seam calls to build a
provenance record in one place: it sets `estimated_cost_usd` to
`estimate_cost(&model, &tokens)`, sets `price_table_version` to
`PRICE_TABLE_VERSION`, and carries the `model`, `tokens`, and `wall_ms` through
unchanged. This is the only place `PRICE_TABLE_VERSION` is stamped onto a record,
so the table version and the prices that produced a cost can never disagree.

### The per-attempt usage log

Expose a public struct `AttemptUsage` (deriving `Debug`, `Clone`, `PartialEq`,
`Eq`, `serde::Serialize`, and `serde::Deserialize`, with
`#[serde(deny_unknown_fields)]`), one coding-agent attempt's reported usage. It is
the immutable per-attempt record the gen event carries in its `usage` list, one
entry per attempt of that gen, burned attempts included, so a reader can see what
every attempt of a gen cost even when only the last attempt succeeded. It carries no
nested array, so a gen's `usage` list stays bounded by the gen's attempt count.
Public fields:

- `attempt: u32`, serde field name `attempt`. The 1-based attempt index within this
  gen.
- `outcome: String`, serde field name `outcome`. This attempt's own loop verdict, a
  free-form short token such as `ok`, `tests-failed`, `deps-gate`, or `agent-error`,
  recorded verbatim from the attempt loop; it is not the gen's `GenOutcome` and is
  not constrained to that enum's tokens.
- `requested_model: String`, serde field name `requestedModel`. The model this
  attempt asked the engine to run, after precedence resolution.
- `resolved_model: String`, serde field name `resolvedModel`. The exact model id the
  engine reported running, or the empty string when the engine reported none.
- `source: String`, serde field name `source`. Which layer supplied the requested
  model, one of `cli-flag`, `frontmatter`, or `lock`.
- `engine: String`, serde field name `engine`. The coarse engine identifier this
  attempt ran on.
- `tokens: TokenUsage`, serde field name `tokens`. The four token counts this
  attempt reported, using the same `TokenUsage` struct the provenance record uses,
  so the token shape lives in exactly one place.
- `cost_usd: Option<String>`, serde field name `costUsd`, skipped from serialization
  when `None`. The cost the engine reported for this attempt as a decimal string in
  US dollars, never a floating-point number so the event's canonical bytes stay
  stable; `None` when the engine reported no cost.
- `duration_ms: u64`, serde field name `durationMs`. The wall-clock milliseconds the
  engine reported for this attempt.
- `num_turns: u32`, serde field name `numTurns`. The model turns the engine reported
  for this attempt.

The `usage: Vec<AttemptUsage>` field on `GenFields` obeys exactly the additive
contract the plural `diagnostics` field obeys: it carries `#[serde(default)]` so a
gen payload that omits the `usage` key deserializes to an empty vector, and
`#[serde(skip_serializing_if = "Vec::is_empty")]` so an empty vector serializes to
no key at all. A gen event that carries no usage is therefore byte-identical, before
and after this amendment, to the event it was, so every gen-event object name pinned
before this amendment is unchanged. When the vector is non-empty it serializes as the
JSON key `usage` whose value is the array of its entries in order, each a canonical
object, sorted among the sibling `fields` keys by the canonical encoder like every
other key. An `AttemptUsage` carries no hash-typed field, so `validate_event` gains
no new hash check for it and the schema adds no new `StoreObjectError` variant; its
only strictness is the `#[serde(deny_unknown_fields)]` on `AttemptUsage` (and on the
`TokenUsage` it nests), so a stray key inside either object is rejected as
`StoreObjectError::Malformed` through the normal deserialization path. The `usage`
list is confined to `GenFields`; the other seven payload kinds gain no such field,
and adding `usage` as a known optional field to `GenFields` never weakens its
`#[serde(deny_unknown_fields)]`.

### The mode, outcome, and classification enums

Each of these derives `Debug`, `Clone`, `Copy`, `PartialEq`, `Eq`,
`serde::Serialize`, and `serde::Deserialize`, and serializes as a single JSON
string. Pin each variant to its exact wire token; an input string outside a set is
a deserialization failure:

- `GenMode`: `Full` renders `full`, `Incremental` renders `incremental`, `Force`
  renders `force`.
- `GenOutcome`: `Ok` renders `ok`, `Failed` renders `failed`, `Interrupted`
  renders `interrupted`.
- `DerivationOutcome`: `Ok` renders `ok`, `Retried` renders `retried`, `Failed`
  renders `failed`, `Interrupted` renders `interrupted`.
- `LegacyClassification`: `Exact` renders `exact`, `MissingPrefix` renders
  `missing-prefix`, `InconsistentBefore` renders `inconsistent-before`,
  `InconsistentAfter` renders `inconsistent-after`, `Unreconstructable` renders
  `unreconstructable`.

### The non-advancing outcome rule

A failed or interrupted step never advances authority: its after-state equals its
before-state. Concretely, both are equal, or both are absent. This rule applies to
exactly two payloads:

- a `Gen` payload whose outcome is `Failed` or `Interrupted`, and
- a `Derivation` payload whose outcome is `Failed` or `Interrupted`.

For such an event, `state_before` must equal `state_after` as options: both
`None`, or both `Some` and equal. A `Gen` with outcome `Ok`, and a `Derivation`
with outcome `Ok` or `Retried`, may advance and are not constrained this way.

### Validating an event

Expose `validate_event(value: serde_json::Value) -> Result<Event,
StoreObjectError>`: deserialize the JSON value into an `Event`, returning
`StoreObjectError::Malformed` on any deserialization failure (an unknown top-level
field, an unknown field inside the payload's `fields`, an unknown field inside a
`provenance`, `tokens`, or `usage`-entry object, an unknown `kind` token, an unknown mode,
outcome, or classification token, a value of the wrong JSON type), then apply
these semantic checks, returning the first failure:

- `module` must be non-empty, else `StoreObjectError::EmptyModule`.
- `ordinal` must be at least 1, else `StoreObjectError::InvalidOrdinal`.
- Every hash-typed reference must be a well-formed object name (sixty-four
  lowercase hex): each entry of `parents`; each `Some(StateRef::State(_))` among
  `state_before` and `state_after` (the `Unknown` sentinel and `None` are exempt);
  and the payload's hash fields (`taskBundle`; `bundle`; `amendmentBundle`; a
  present `diagnostic`; `originalLine`). Any malformed hash fails as
  `StoreObjectError::MalformedHash`. The event-level `attemptId`, when present, and
  every entry of the plural `diagnostics` list on a `Gen` or `Derivation` payload
  are free-form strings and are NOT subjected to this hash check, per the
  diagnostics-field ruling above; validation never rejects a non-hash `attemptId`
  or a non-hash `diagnostics` entry. A `provenance` record carries no hash-typed
  field and contributes no hash check, and neither does any `AttemptUsage` entry of a
  `Gen` payload's `usage` list, so validation never rejects a usage entry on hash
  grounds.
- The non-advancing outcome rule above must hold; a violating event fails as
  `StoreObjectError::NonAdvancingOutcome`.

## The snapshot kind

Expose a public struct `Snapshot` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`,
`serde::Serialize`, and `serde::Deserialize`, with
`#[serde(deny_unknown_fields)]`), a commit. Public fields:

- `parents: Vec<String>`, serde field name `parents`. One parent, or two at a
  merge. Always present.
- `seq: u64`, serde field name `seq`. The sequence number, equal to the committed
  ordinal. It is a `u64`.
- `root: std::collections::BTreeMap<String, RootEntry>`, serde field name `root`.
  The root map, module name to its `RootEntry`, keyed and serialized in sorted
  order via `BTreeMap`.

Expose a public struct `RootEntry` (same derives, same
`#[serde(deny_unknown_fields)]`), one module's entry in the root map. Public
fields:

- `module_state: String`, serde field name `moduleState`. The module-state
  object's hash.
- `event_head: String`, serde field name `eventHead`. The module's event-head
  object hash.

### Validating a snapshot

Expose `validate_snapshot(value: serde_json::Value) -> Result<Snapshot,
StoreObjectError>`: deserialize into a `Snapshot`, returning
`StoreObjectError::Malformed` on any deserialization failure, then apply these
semantic checks, returning the first failure:

- `parents` must have length 1 or 2, else `StoreObjectError::InvalidParentCount`.
- Every parent hash, and every root entry's `moduleState` and `eventHead`, must be
  a well-formed object name (sixty-four lowercase hex), else
  `StoreObjectError::MalformedHash`.
- Every key of `root` must be a non-empty string, else
  `StoreObjectError::EmptyKey`.

## The error type

Expose a public enum `StoreObjectError` (deriving `Debug`, `Clone`, `PartialEq`,
and `Eq`) with exactly these variants, one per failure mode above:

- `Malformed(String)`, carrying the underlying deserialization message, for any
  structural or type failure surfaced by serde (an unknown field, a missing
  required field, an unknown enum token, a wrong JSON type).
- `EmptyModule`, an event whose module is empty.
- `InvalidOrdinal`, an event whose ordinal is less than 1.
- `MalformedHash`, a hash-typed field that is not sixty-four lowercase hex.
- `NonAdvancingOutcome`, a failed or interrupted step whose before and after
  states are not equal.
- `InvalidParentCount`, a snapshot whose parent count is not 1 or 2.
- `EmptyKey`, an empty key in a `targets` or `root` map.

## Naming a built object through `store_hash`

For each of the three kinds, expose a function that returns the object's name, the
SHA-256 of its canonical-JSON envelope, by composing `store_hash`. Each serializes
the value to a `serde_json::Value`, and returns `store_hash::object_name(kind,
&store_hash::canonical_json(&value))` for the matching `ObjectKind`:

- `module_state_object_name(state: &ModuleState) -> String`, with
  `ObjectKind::ModuleState`.
- `event_object_name(event: &Event) -> String`, with `ObjectKind::Event`.
- `snapshot_object_name(snapshot: &Snapshot) -> String`, with
  `ObjectKind::Snapshot`.

These do not reimplement canonical JSON, envelope framing, or hashing; they call
`store_hash`. The canonical bytes fed to the envelope are exactly
`store_hash::canonical_json` applied to the serialized value, so a round-trip
through `store_hash::verify_object` over the framed envelope succeeds and reports
the matching kind.

## Fixtures the tests pin

These fixtures and hash constants are referenced by name in the test suite. The
hash constants are each a sixty-four-character string of a single repeated
character: `A` is sixty-four `a` characters, `B` sixty-four `b`, `C` sixty-four
`c`, `D` sixty-four `d`, `E` sixty-four `e`, `F` sixty-four `f`, and `H1` through
`H8` are sixty-four repetitions of the digits `1` through `8` respectively. All
are well-formed lowercase-hex object names.

- **MS_MIN**: a `ModuleState` with `promptBlob` = `A`, `blockIndex` = `B`, `mapl`
  = `None`, `ir` = `None`, and empty `targets`. Its canonical bytes are exactly
  `{"blockIndex":"<B>","promptBlob":"<A>","targets":{}}` followed by one newline;
  its envelope is `napl-store module-state v1 175\n` followed by those canonical
  bytes; its object name is
  `ab63db013784f331f93f17786b8ea92f9a89736c44686ea112223ee03854dc94`.
- **MS_RICH**: a `ModuleState` with `promptBlob` = `A`, `blockIndex` = `B`, `mapl`
  = `Some(C)`, `ir` = `Some(D)`, and one target `rust` whose `TargetArtifacts` has
  `generatedTree` = `E` and `attribution` = `Some(F)`. Its object name is
  `9dca13259e9b91d24853a8b187dd9b309b2e2bd2c614c2edec089da5ad2fa9af`.
- **EV_GEN**: an `Event` with `parents` = `[H1]`, `module` = `greeting`, `target`
  = `Some("rust")`, `ordinal` = 5, `timestamp` = `2026-07-25T00:00:00Z`, `engine`
  = `opus`, `state_before` = `Some(State(H2))`, `state_after` = `Some(State(H3))`,
  and payload `Gen` with `mode` = `Full`, `outcome` = `Ok`, `attempts` = 1,
  `taskBundle` = `H4`, and `provenance` = `None`. Its envelope is
  `napl-store event v1 499\n` followed by its canonical bytes; its object name is
  `dc807c63cc0b542fde0132415814a66183931ce2b7334662dc8fb3810948ae9f`. Because its
  `provenance` is `None` and that field is skipped when `None`, its canonical bytes,
  envelope, and object name are exactly the same as before provenance existed: this
  fixture is unchanged by the provenance addition and its pins are byte-identical.
- **EV_LEGACY**: an `Event` with `parents` = `[]`, `module` = `greeting`, `target`
  = `None`, `ordinal` = 1, `timestamp` = `2026-07-25T00:00:00Z`, `engine` = `""`,
  `state_before` = `Some(Unknown)`, `state_after` = `Some(Unknown)`, and payload
  `Legacy` with `originalLine` = `H5` and `classification` = `MissingPrefix`. Its
  object name is
  `fba5e4f9532e4dd01d1f9571b46afafced354533db1730806acb703643fd05f4`.
- **EV_GEN_INT**: an `Event` identical in shape to EV_GEN but carrying the two new
  amendment fields, an interrupted gen recovered from an attempt. Its `attempt_id`
  is `Some("att-0001")`; `parents` = `[H1]`, `module` = `greeting`, `target` =
  `Some("rust")`, `ordinal` = 5, `timestamp` = `2026-07-25T00:00:00Z`, `engine` =
  `opus`; `state_before` = `Some(State(H2))` and `state_after` = `Some(State(H2))`,
  equal per the non-advancing rule; and payload `Gen` with `mode` = `Full`,
  `outcome` = `Interrupted`, `attempts` = 1, `taskBundle` = `H4`, and `diagnostics`
  = `vec![H3]` (one diagnostic blob hash carried over). Its canonical bytes are
  exactly
  `{"attemptId":"att-0001","engine":"opus","module":"greeting","ordinal":5,"parents":["<H1>"],"payload":{"fields":{"attempts":1,"diagnostics":["<H3>"],"mode":"full","outcome":"interrupted","taskBundle":"<H4>"},"kind":"gen"},"stateAfter":"<H2>","stateBefore":"<H2>","target":"rust","timestamp":"2026-07-25T00:00:00Z"}`
  followed by one newline; its envelope is `napl-store event v1 614\n` followed by
  those canonical bytes; and its object name is
  `17f796f1f623dc65d2f596336befb1e062c619ca1d6f87aa3e76245c5e37420e`. It proves the
  new `attemptId` sorts to the front of the event's canonical keys and the new
  `diagnostics` sorts between `attempts` and `mode` inside the gen `fields`.
- **DERIV_BOTH**: an `Event` whose payload is a `Derivation` carrying both the
  pre-existing singular `diagnostic` and the new plural `diagnostics`, proving the
  two coexist independently. Its `attempt_id` is `Some("att-0002")`; `parents` =
  `[H1]`, `module` = `greeting`, `target` = `None`, `ordinal` = 6, `timestamp` =
  `2026-07-25T00:00:00Z`, `engine` = `opus`; `state_before` = `Some(State(H2))` and
  `state_after` = `Some(State(H2))`, equal per the non-advancing rule; and payload
  `Derivation` with `derivation` = `mapl`, `outcome` = `Interrupted`, `attempts` =
  1, `error` = the empty string, `diagnostic` = `Some(H5)`, and `diagnostics` =
  `vec![H6, H7]`. The three hashes `H5`, `H6`, and `H7` are pairwise distinct, so
  the singular `diagnostic` and each entry of the plural `diagnostics` are provably
  different values. Its canonical bytes are exactly
  `{"attemptId":"att-0002","engine":"opus","module":"greeting","ordinal":6,"parents":["<H1>"],"payload":{"fields":{"attempts":1,"derivation":"mapl","diagnostic":"<H5>","diagnostics":["<H6>","<H7>"],"error":"","outcome":"interrupted"},"kind":"derivation"},"stateAfter":"<H2>","stateBefore":"<H2>","timestamp":"2026-07-25T00:00:00Z"}`
  followed by one newline; its envelope is `napl-store event v1 689\n` followed by
  those canonical bytes; and its object name is
  `2ac016d8ff0d0cd4f01ab9b383989ca448665cfc9fe14299d0d08e61a93cf56b`.
- **EV_GEN_OPPRES**: an `Event` whose payload is a `Gen` whose `diagnostics` list
  carries a single verbatim non-hash operation token, proving the plural
  `diagnostics` is not subjected to the hash check. Its `attempt_id` is
  `Some("att-0003")`; `parents` = `[H1]`, `module` = `greeting`, `target` =
  `Some("rust")`, `ordinal` = 7, `timestamp` = `2026-07-25T00:00:00Z`, `engine` =
  `opus`; `state_before` = `Some(State(H2))` and `state_after` = `Some(State(H2))`,
  equal per the non-advancing rule; and payload `Gen` with `mode` = `Full`,
  `outcome` = `Interrupted`, `attempts` = 1, `taskBundle` = `H4`, and `diagnostics`
  = `vec!["vendor-sync".to_string()]`, the literal non-hash string `vendor-sync`.
  Its canonical bytes are exactly
  `{"attemptId":"att-0003","engine":"opus","module":"greeting","ordinal":7,"parents":["<H1>"],"payload":{"fields":{"attempts":1,"diagnostics":["vendor-sync"],"mode":"full","outcome":"interrupted","taskBundle":"<H4>"},"kind":"gen"},"stateAfter":"<H2>","stateBefore":"<H2>","target":"rust","timestamp":"2026-07-25T00:00:00Z"}`
  followed by one newline; its envelope is `napl-store event v1 561\n` followed by
  those canonical bytes; and its object name is
  `d894b56fc66567fac5290b7ffda3ccddcad0295741a459de417510dc824ac474`.
  `validate_event` accepts it, and the non-hash token `vendor-sync` survives the
  round trip unchanged.
- **EV_GEN_PROV**: the `EV_GEN` event with its `Gen` payload's `provenance` set to
  `Some` of a `Provenance` whose `model` = `claude-opus-4-8`, `tokens` =
  `TokenUsage { input: 1000, output: 500, cache_read: None, cache_write: None }`,
  `estimated_cost_usd` = `Some("0.0525")`, `wall_ms` = `12345`, and
  `price_table_version` = `1`. This is exactly the record
  `provenance_from_usage("claude-opus-4-8", TokenUsage { input: 1000, output: 500,
  cache_read: None, cache_write: None }, 12345)` produces, because
  `estimate_cost("claude-opus-4-8", &tokens)` over input `1000` and output `500` at
  the opus rate is `0.0525`. Its canonical bytes are exactly
  `{"engine":"opus","module":"greeting","ordinal":5,"parents":["<H1>"],"payload":{"fields":{"attempts":1,"mode":"full","outcome":"ok","provenance":{"estimatedCostUsd":"0.0525","model":"claude-opus-4-8","priceTableVersion":1,"tokens":{"input":1000,"output":500},"wallMs":12345},"taskBundle":"<H4>"},"kind":"gen"},"stateAfter":"<H3>","stateBefore":"<H2>","target":"rust","timestamp":"2026-07-25T00:00:00Z"}`
  followed by one newline, a payload of six hundred forty-two bytes; its envelope
  is `napl-store event v1 642\n` followed by those canonical bytes; its object name
  is `ba63bb11bc2e25378f533be8f8b5a019e12418f97c5050c068e28af75b391032`.
- **EV_GEN_PROV_CACHE**: the `EV_GEN` event with its `Gen` payload's `provenance`
  set to `Some` of a `Provenance` whose `model` = `claude-opus-4-8`, `tokens` =
  `TokenUsage { input: 1000, output: 500, cache_read: Some(2000), cache_write:
  Some(100) }`, `estimated_cost_usd` = `Some("0.084")`, `wall_ms` = `12345`, and
  `price_table_version` = `1`. The cost `0.084` is what `estimate_cost` produces by
  folding the `2000` cache-read and `100` cache-write tokens into the input rate
  alongside the `1000` input tokens. Its canonical bytes are exactly
  `{"engine":"opus","module":"greeting","ordinal":5,"parents":["<H1>"],"payload":{"fields":{"attempts":1,"mode":"full","outcome":"ok","provenance":{"estimatedCostUsd":"0.084","model":"claude-opus-4-8","priceTableVersion":1,"tokens":{"cacheRead":2000,"cacheWrite":100,"input":1000,"output":500},"wallMs":12345},"taskBundle":"<H4>"},"kind":"gen"},"stateAfter":"<H3>","stateBefore":"<H2>","target":"rust","timestamp":"2026-07-25T00:00:00Z"}`
  followed by one newline, a payload of six hundred seventy-five bytes; its object
  name is `e1588ae3e90973e666629e4ec3873ed095a41df9806b9e229b16471c9acad3be`.
- **EV_GEN_PROV_UNKNOWN**: the `EV_GEN` event with its `Gen` payload's `provenance`
  set to `Some` of a `Provenance` whose `model` = `gpt-4o`, `tokens` =
  `TokenUsage { input: 1000, output: 500, cache_read: None, cache_write: None }`,
  `estimated_cost_usd` = `None`, `wall_ms` = `12345`, and `price_table_version` =
  `1`. Because `gpt-4o` is not in the price table, `estimate_cost` returns `None`
  and the record carries no `estimatedCostUsd`, yet still carries its tokens and
  its `priceTableVersion`. Its canonical bytes are exactly
  `{"engine":"opus","module":"greeting","ordinal":5,"parents":["<H1>"],"payload":{"fields":{"attempts":1,"mode":"full","outcome":"ok","provenance":{"model":"gpt-4o","priceTableVersion":1,"tokens":{"input":1000,"output":500},"wallMs":12345},"taskBundle":"<H4>"},"kind":"gen"},"stateAfter":"<H3>","stateBefore":"<H2>","target":"rust","timestamp":"2026-07-25T00:00:00Z"}`
  followed by one newline, a payload of six hundred five bytes; its object name is
  `6557d08b593fff22a1cbb29f5bdd7da893e42d87e42c3290043976668a00bbdf`.
- **EV_GEN_USAGE**: the `EV_GEN` event with its `Gen` payload's `usage` set to a
  two-entry `Vec<AttemptUsage>` proving the per-attempt log round-trips and carries
  burned attempts. The first entry is a burned attempt: `attempt` = 1, `outcome` =
  `tests-failed`, `requested_model` = `sonnet`, `resolved_model` =
  `claude-sonnet-4-5`, `source` = `frontmatter`, `engine` = `claude`, `tokens` =
  `TokenUsage { input: 1000, output: 500, cache_read: None, cache_write: None }`,
  `cost_usd` = `Some("0.0525")`, `duration_ms` = `12345`, `num_turns` = 2. The
  second entry is the winning attempt: `attempt` = 2, `outcome` = `ok`,
  `requested_model` = `sonnet`, `resolved_model` = `claude-sonnet-4-5`, `source` =
  `frontmatter`, `engine` = `claude`, `tokens` = `TokenUsage { input: 2000, output:
  800, cache_read: Some(4000), cache_write: Some(200) }`, `cost_usd` =
  `Some("0.12")`, `duration_ms` = `20000`, `num_turns` = 3. Its `provenance` stays
  `None`. This fixture is pinned by structure only: because its object name depends
  on the content hash, no object-name or envelope-length pin is given here, and its
  tests assert round-trip equality, that it verifies as an event, that the `usage`
  key is present in its canonical bytes while absent from `EV_GEN`'s, and that a
  usage entry or its nested `tokens` object carrying a stray key is rejected as
  `Malformed`. Within each usage entry the canonical encoder sorts the keys as
  `attempt`, `costUsd`, `durationMs`, `engine`, `numTurns`, `outcome`,
  `requestedModel`, `resolvedModel`, `source`, `tokens`, and the `usage` key sorts
  last among the gen `fields` keys, after `taskBundle`.
- **EV_DERIV_PROV**: an `Event` with `parents` = `[H1]`, `module` = `greeting`,
  `target` = `Some("rust")`, `ordinal` = 6, `timestamp` = `2026-07-25T00:00:00Z`,
  `engine` = `opus`, `state_before` = `Some(State(H2))`, `state_after` =
  `Some(State(H3))`, and payload `Derivation` with `derivation` = `mapl`, `outcome`
  = `Ok`, `attempts` = 1, `error` = the empty string, `diagnostic` = `None`, and
  `provenance` = `Some` of a `Provenance` whose `model` = `claude-sonnet-4-5`,
  `tokens` = `TokenUsage { input: 2000, output: 800, cache_read: None, cache_write:
  None }`, `estimated_cost_usd` = `Some("0.018")`, `wall_ms` = `4096`, and
  `price_table_version` = `1`. The cost `0.018` is what `estimate_cost` produces
  over input `2000` and output `800` at the sonnet rate. Its object name is
  `d084c97dd4de38f5974f5f8dabfb63e060378b872d6e3483780209b115f95bce`.
- **SNAP**: a `Snapshot` with `parents` = `[H6]`, `seq` = 5, and one root entry
  `greeting` whose `RootEntry` has `moduleState` = `H7` and `eventHead` = `H8`.
  Its object name is
  `cb82801a441f25b1a80aa310fe3d4b15c0c64cafff6b0be799c53d22649a1f64`.

## Test and code discipline

The frontmatter test suite is a contract, not a sketch. Each case in it is
realized by its own dedicated test function that exercises only that case, so the
number of dedicated tests is at least the number of frontmatter cases. Never fold
two or more cases into one shared test, and a single test that loops over a table
of inputs never counts as the dedicated test any of those inputs requires: such a
combined test may exist only as an extra. Cases that differ only in their input
while sharing an expected value are still distinct cases, each owed its own
dedicated test. In particular, each wire-string case gets its own test: the three
`GenMode` strings, the three `GenOutcome` strings, the four `DerivationOutcome`
strings, the five `LegacyClassification` strings, and the eight `EventPayload`
kind tokens are each their own dedicated test, even though several share the token
`ok`, `failed`, or `interrupted`. Likewise every case that expects `Malformed`
(the unknown module-state field, the missing promptBlob, the missing blockIndex,
the wrong-typed targets, the unknown top-level event field, the unknown
payload-fields field, the unknown payload-wrapper sibling key, the unknown kind
token, the wrong-typed ordinal, the ordinal over the u64 range, the attempts over
the u32 range, the seq over the u64 range, the four unknown enum-token cases, the
unknown target-artifacts field, the unknown root-entry field, the unknown
provenance field, and the unknown token-usage field), every case that expects
`MalformedHash`, every case that expects `EmptyKey`, every case that expects
`NonAdvancingOutcome`, and every integer-width boundary case that is accepted (the
ordinal at the largest u64, the attempts at the largest u32, and the seq at the
largest u64), gets its own dedicated test whatever shared loop may also exist as an
extra. Each integer-width boundary case pins its exact literal integer in its own
test: `18446744073709551615` for a largest-u64 field accepted,
`18446744073709551616` for a field one past the u64 range rejected as `Malformed`,
`4294967295` for the largest-u32 attempts accepted, and `4294967296` for attempts
one past the u32 range rejected as `Malformed`.

Inside a case's dedicated test, hand the code exactly the fixture that case gives,
byte for byte, and assert its pinned expectation verbatim: no shorter or more
convenient stand-in, no re-derivation of a value the case pins as a literal, and
no weakening of a pinned equality into an inequality-only or recomputed check. The
byte-pinned cases assert their exact literals: MS_MIN canonicalizes to
`{"blockIndex":"<B>","promptBlob":"<A>","targets":{}}` plus one newline, names to
`ab63db013784f331f93f17786b8ea92f9a89736c44686ea112223ee03854dc94`, and frames the
envelope beginning `napl-store module-state v1 175\n`; EV_GEN canonicalizes to its
pinned bytes, names to
`dc807c63cc0b542fde0132415814a66183931ce2b7334662dc8fb3810948ae9f`, and frames the
envelope beginning `napl-store event v1 499\n`; EV_LEGACY canonicalizes to its
pinned bytes with both state fields the literal string `unknown` and names to
`fba5e4f9532e4dd01d1f9571b46afafced354533db1730806acb703643fd05f4`; SNAP
canonicalizes to its pinned bytes and names to
`cb82801a441f25b1a80aa310fe3d4b15c0c64cafff6b0be799c53d22649a1f64`; and MS_RICH
canonicalizes to its pinned bytes
`{"blockIndex":"<B>","ir":"<D>","mapl":"<C>","promptBlob":"<A>","targets":{"rust":{"attribution":"<F>","generatedTree":"<E>"}}}`
plus one newline and names to
`9dca13259e9b91d24853a8b187dd9b309b2e2bd2c614c2edec089da5ad2fa9af`. The MS_RICH
canonical-bytes case owns its own dedicated test that asserts that pinned
canonical-bytes literal, separate from the MS_RICH name test and separate from any
semantic round-trip test: a round-trip-equal or validate check never stands in for
the literal byte assertion the canonical-bytes case pins. Where a case pins
canonical bytes, obtain them as `store_hash::canonical_json` applied to the
serialized value and compare to the literal; where a case pins an object name,
obtain it from the matching naming function and compare to the literal; where a
case pins envelope bytes, frame them through `store_hash::envelope_bytes` over the
canonical payload and compare to the literal.

A dedicated test asserts only its own case and nothing more: the MS_MIN name test
asserts only that pinned digest, leaving the canonical-bytes shape to the case that
owns it, and the absent-mapl-and-ir case asserts only that the canonical bytes
carry no `mapl` and no `ir` key. Each verifier round-trip case builds the exact
fixture its own case names, never a heavier or different fixture substituted for
it: the module-state verifier case builds MS_MIN and never MS_RICH, the event
verifier case builds EV_GEN, and the snapshot verifier case builds SNAP; each names
its object through the matching naming function, frames its envelope, and asserts
`store_hash::verify_object` returns success carrying the matching kind.

The absent-target-omission case is distinct from the absent-mapl-and-ir case and
gets its own dedicated test: it builds EV_LEGACY, whose `target` is `None`, and
asserts that its canonical bytes carry no `target` key, asserting nothing else.

### Provenance case discipline

The provenance cases are their own distinct cases and are each realized by their
own dedicated test with the fixture's literal values copied verbatim; no
provenance case is discharged by any other. In particular:

- The EV_GEN_PROV canonical-bytes case builds EV_GEN_PROV, obtains its canonical
  bytes as `store_hash::canonical_json` of the serialized event, and asserts the
  exact six-hundred-forty-two-byte literal the case pins, with the `provenance`
  object's keys in the canonical sorted order `estimatedCostUsd`, `model`,
  `priceTableVersion`, `tokens`, `wallMs` and the `provenance` key itself sorted
  between `outcome` and `taskBundle` inside the gen `fields`. The EV_GEN_PROV name
  case asserts only the object name
  `ba63bb11bc2e25378f533be8f8b5a019e12418f97c5050c068e28af75b391032`; the
  EV_GEN_PROV envelope case frames the envelope beginning `napl-store event v1
  642\n` through `store_hash::envelope_bytes`; the EV_GEN_PROV verifier case names,
  frames, and asserts `store_hash::verify_object` returns success reporting kind
  event; and the EV_GEN_PROV round-trip case serializes EV_GEN_PROV, recovers it
  through `validate_event`, and asserts the recovered event equals the original
  verbatim, its `Provenance` and `TokenUsage` preserved field for field, never
  weakened into an `is_ok` acceptance.
- The gen-without-provenance omission case builds EV_GEN, whose `provenance` is
  `None`, and asserts only that its canonical bytes carry no `provenance` key,
  asserting nothing else; it is distinct from the EV_GEN canonical-bytes, name,
  envelope, and verifier cases and never stands in for them, and they never stand
  in for it.
- The EV_DERIV_PROV name case asserts only the object name
  `d084c97dd4de38f5974f5f8dabfb63e060378b872d6e3483780209b115f95bce`; the
  EV_DERIV_PROV round-trip case serializes EV_DERIV_PROV, recovers it through
  `validate_event`, and asserts equality verbatim, preserving its derivation
  provenance including the `claude-sonnet-4-5` model and the `0.018` cost.
- The EV_GEN_PROV_CACHE canonical-bytes case builds EV_GEN_PROV_CACHE and asserts
  its exact six-hundred-seventy-five-byte literal, in which the `tokens` object
  carries `cacheRead` and `cacheWrite` in canonical sorted order ahead of `input`
  and `output` and the cost is `0.084`; the EV_GEN_PROV_CACHE round-trip case
  recovers it through `validate_event` and asserts equality verbatim, its
  `cache_read` and `cache_write` `Some` values preserved.
- The EV_GEN_PROV_UNKNOWN canonical-bytes case builds EV_GEN_PROV_UNKNOWN and
  asserts its exact six-hundred-five-byte literal, which carries no
  `estimatedCostUsd` key; the EV_GEN_PROV_UNKNOWN name case asserts only the object
  name `6557d08b593fff22a1cbb29f5bdd7da893e42d87e42c3290043976668a00bbdf`; the
  omission case asserts only that its canonical bytes carry no `estimatedCostUsd`
  key, asserting nothing else and never standing in for the canonical-bytes or name
  case; and the round-trip case recovers it through `validate_event` and asserts
  equality verbatim, its `estimated_cost_usd` `None` preserved.
- The five `estimate_cost` cases each call `estimate_cost` directly on the exact
  model and token counts the case names and assert the exact returned value: the
  known-model case over `claude-opus-4-8` with input `1000` and output `500`
  asserts `Some("0.0525")`; the zero-token case over `claude-opus-4-8` with input
  `0` and output `0` asserts `Some("0")`, exercising the empty-fractional branch
  that renders a bare integer; the whole-dollar case over `claude-sonnet-4-5` with
  input `1000000` and output `1000000` asserts `Some("18")`, a second distinct
  empty-fractional case whose whole part is nonzero; the cache-fold case over
  `claude-opus-4-8` with input `1000`, output `500`, cache-read `2000`, and
  cache-write `100` asserts `Some("0.084")`, proving cache tokens join the input
  rate; and the unknown-model case over `gpt-4o` with input `1000` and output `500`
  asserts `None`, proving an absent model yields no cost. Each of these five is its
  own dedicated test with its own literal tokens; the two empty-fractional cases
  (`0` and `18`) are distinct and neither discharges the other, and the cache-fold
  cost case is distinct from the EV_GEN_PROV_CACHE event byte case even though both
  reach `0.084`.
- The unknown-provenance-field rejection case takes the EV_GEN_PROV object's JSON
  and inserts the key `bogus` with integer value `1`, exactly `"bogus": 1`, inside
  its `provenance` object, and asserts the event is rejected as `Malformed`,
  exercising `Provenance`'s `#[serde(deny_unknown_fields)]`. The
  unknown-token-usage-field rejection case takes the EV_GEN_PROV object's JSON and
  inserts `"bogus": 1` inside its `provenance`'s `tokens` object, and asserts
  `Malformed`, exercising `TokenUsage`'s `#[serde(deny_unknown_fields)]`. These two
  are distinct cases inserting the stray key at two different depths and neither
  discharges the other, and neither is a renamed key such as `extra` nor a
  restyled value such as the string `"nope"`.

Each round-trip-equal case builds its own named fixture, serializes it, recovers it
through the matching validator, and asserts the recovered value equals the original
verbatim, never weakening that equality into a mere `is_ok` acceptance and never
substituting a lighter or neighboring fixture. These cases are the MS_RICH
round-trip, the EV_LEGACY round-trip that preserves both `unknown` state sentinels,
the two-parent merge-snapshot round-trip, the six base event round-trips, and the
provenance round-trips (EV_GEN_PROV, EV_DERIV_PROV, EV_GEN_PROV_CACHE, and
EV_GEN_PROV_UNKNOWN), one dedicated test each with the case's literal values copied
verbatim:

- the reword round-trip builds a reword event with `verdict` = `approved`, `batchId`
  = `H1`, and `bundle` = `H4`;
- the reconcile round-trip builds a reconcile event with `driftSummary` = `one file`
  and `amendmentBundle` = `H4`;
- the move round-trip builds a move event with `context` = `relocated greeting.rs`;
- the audit round-trip builds an audit event with `noop` = `true`;
- the revert round-trip builds a revert event with `reason` = `superseded by newer
  gen`;
- the derivation round-trip builds a derivation event with `derivation` = `mapl`,
  `outcome` = `ok`, `attempts` = `1`, `error` the empty string, `diagnostic`
  absent, and `provenance` absent.

None of these round-trip cases is discharged by the like-named payload-kind tag
case: a tag case that only inspects the serialized `kind` token, and that carries
its own unrelated field values such as `accepted`, `batch-1`, `one file drifted`,
`src/greeting.rs`, or `bad gen`, is a separate case and never stands in for the
round-trip case that owns these literal values. The base ok-derivation round-trip,
whose `provenance` is absent, is a separate case from the EV_DERIV_PROV round-trip,
whose `provenance` is present, and neither discharges the other. The two-parent
merge-snapshot round-trip builds a snapshot with `parents` = `[H6, H7]`, `seq` =
`6`, and one root entry `greeting`, serializes it, recovers it through
`validate_snapshot`, and asserts the recovered snapshot equals the original,
preserving both parents and the `seq` value `6`; it never keeps SNAP's single
parent or its `seq` value `5`, and never weakens the equality into an `is_ok`
check.

The absent-versus-unknown-versus-known case constructs all three state situations
in its own test and asserts every expectation the case declares: an absent state
that is `None`, an unknown state that is `Some(StateRef::Unknown)` (the sentinel),
and a known state that is `Some(StateRef::State(H2))` carrying that hash, then
asserts the absent one is `None`, the unknown one is the sentinel, the known one
carries `H2`, and that all three are pairwise distinct. It never collapses to a
single absent-versus-unknown comparison and never drops the known state.

The non-advancing cases each construct exactly the described event and assert
accept or the pinned `NonAdvancingOutcome` error: the failed-gen-equal-states and
failed-gen-both-absent and retried-derivation-advances and ok-gen-advances cases
accept, while the failed-gen-mismatch, interrupted-gen-mismatch,
failed-derivation-mismatch, and interrupted-derivation-mismatch cases each reject
with `NonAdvancingOutcome`, each in its own test.

The rejection cases construct exactly the malformed JSON the case describes, built
by taking the named fixture's JSON and applying only the one described mutation
using that mutation's exact literal tokens, and assert the pinned error variant.
The mutation literal is transcribed verbatim from the case, never paraphrased into
a more convenient stand-in, because the exact bytes are the point of the test. In
particular:

- the extra-key cases (the unknown module-state field on MS_MIN, the unknown
  target-artifacts field on MS_RICH, the unknown top-level event field on EV_GEN, the
  unknown payload-fields field on EV_GEN, the unknown payload-wrapper sibling key on
  EV_GEN, the unknown provenance field on EV_GEN_PROV, the unknown token-usage field
  on EV_GEN_PROV, the unknown snapshot top-level field on SNAP, and the unknown
  root-entry field on SNAP) each insert the key named `bogus` with the integer value
  `1`, exactly `"bogus": 1`, never a renamed key such as `extra` and never a restyled
  value such as the string `"nope"`; the unknown snapshot top-level field inserts
  `"bogus": 1` at the top level of SNAP and is a separate case from the unknown
  root-entry field, which instead inserts `"bogus": 1` inside SNAP's one root entry,
  and neither discharges the other;
- the three-parent snapshot rejection sets `parents` to exactly the three distinct
  hashes `[H6, H7, H8]`, never a repeated hash such as `[H6, H6, H6]`;
- the empty-target-key rejection starts from MS_RICH and renames its one target key
  `rust` to the empty string, reaching `EmptyKey`, never a fresh MS_MIN-based state
  into which a newly constructed empty-keyed target record is inserted;
- the empty-root-key rejection starts from SNAP and renames its one root key
  `greeting` to the empty string, reaching `EmptyKey`;
- the wrong-typed-targets case sets `targets` to the empty JSON array `[]`, never to
  a string such as `"rust"`;
- the wrong-typed-ordinal case sets `ordinal` to the JSON string `"5"`, never to a
  different string such as `"five"`;
- the unknown-kind case sets `payload.kind` to the exact token `frobnicate`, never
  to a different word such as `nope`;
- the four unknown-enum-token cases (gen mode, gen outcome, derivation outcome, and
  legacy classification) each set the field to the exact token `bogus`, never to a
  different word such as `nope`.

The payload-wrapper sibling case adds the key `bogus` with value `1` to the payload
object itself, beside `kind` and `fields`, and asserts the event is rejected as
`Malformed`; this exercises the wrapper's own strictness and is distinct from the
payload-fields case, which puts `"bogus": 1` inside the `fields` object instead, and
from the provenance and token-usage cases, which put it one and two levels deeper
inside the gen fields. Any further fixture beyond this suite lives in its own
separately named supplemental test rather than riding along inside a suite case's
test; additional tests are welcome once every case has its dedicated test, but they
never replace or subsume a suite case.

The amendment cases for the additive `diagnostics` and `attemptId` fields are each
owed their own dedicated verbatim test and none discharges another. The two
skip-when-empty and skip-when-absent omission cases build EV_GEN, whose gen payload
carries an empty `diagnostics` and whose event carries no `attemptId`, and assert
respectively that the canonical bytes carry no `diagnostics` key and no `attemptId`
key; each asserts only its own absence and neither restates EV_GEN's full canonical
bytes, which the pre-amendment EV_GEN canonical-bytes case already owns unchanged.
The derivation empty-diagnostics omission case builds the ok derivation event with
`diagnostic` absent and `diagnostics` empty and asserts its canonical bytes carry no
`diagnostics` key, distinct from the derivation round-trip case that shares its
shape. The EV_GEN_INT trio (its canonical-bytes case, its object-name case pinning
`17f796f1f623dc65d2f596336befb1e062c619ca1d6f87aa3e76245c5e37420e`, and its
envelope-bytes case pinning the `napl-store event v1 614\n` frame) are three separate
dedicated tests, each asserting only its own pinned literal, plus a fourth EV_GEN_INT
round-trip case asserting the recovered event equals the original with both new
fields preserved; the byte cases prove the amended key order, `attemptId` sorting to
the front of the event object and `diagnostics` sorting between `attempts` and `mode`
inside the gen `fields`. The DERIV_BOTH canonical-bytes case, the DERIV_BOTH
object-name case pinning
`2ac016d8ff0d0cd4f01ab9b383989ca448665cfc9fe14299d0d08e61a93cf56b`, and the DERIV_BOTH
round-trip case are three separate dedicated tests; the round-trip case asserts the
recovered derivation carries `diagnostic` equal to `H5` and `diagnostics` equal to
`vec![H6, H7]` independently, never collapsing the singular field into the plural one
nor the reverse. The EV_GEN_OPPRES canonical-bytes case and the EV_GEN_OPPRES accepts
case are two separate dedicated tests: the bytes case pins the literal carrying the
verbatim `vendor-sync` token, and the accepts case asserts `validate_event` returns
`Ok` over an event whose sole non-standard feature is that `diagnostics` entry, never
weakening the acceptance into an `is_ok` over a different event and never letting the
hash check reject the non-hash token. Every byte-pinned amendment case obtains its
bytes exactly as the pre-existing byte cases do, `store_hash::canonical_json` for
canonical bytes, the matching naming function for the object name, and
`store_hash::envelope_bytes` for the envelope, comparing to the full pinned literal
and never a prefix or a re-derivation.

Closing mandate on one-to-one case fidelity. Every case in the frontmatter test suite
above, without exception, is realized by exactly one dedicated test that hands the code
that case's own fixture with its literal values copied verbatim from the case, and
asserts that case's own pinned expectation, neither narrower nor recomputed. A test
that inspects a different or narrower property than its case declares, that swaps in a
lighter or neighboring fixture, that weakens a pinned equality into an `is_ok` or
inequality-only check, or that reuses a sibling case's values, does not discharge the
case and leaves it untested. Two cases that share a shape but differ in a fixture value
or in the property asserted are two separate cases, each owed its own verbatim test: a
payload-kind tag case never discharges the like-named round-trip case, a hash-rejection
case never discharges a round-trip case, the snapshot top-level extra-field case never
discharges the root-entry extra-field case, the gen-without-provenance omission case
never discharges the EV_GEN canonical-bytes case, the EV_GEN_PROV canonical-bytes case
never discharges its own name or envelope or round-trip case, the two empty-fractional
cost cases (`0` and `18`) never discharge each other, the two-parent merge round-trip
never reuses SNAP's single parent or its `seq` value `5`, the three-parent rejection uses
`[H6, H7, H8]` and never `[H6, H6, H6]`, and the empty-target-key rejection renames
MS_RICH's `rust` key rather than constructing a new record on MS_MIN. Supplemental
tests beyond the suite are named for what they add and are never counted as, nor
substituted for, any suite case's dedicated test. The number of dedicated tests is
therefore at least the number of frontmatter cases, and each case above is discharged
by its own verbatim test.

Write no explanatory line or block comments in the generated code, and no doc
comment on any private item. The crate keeps its module-level `//!` summary, and a
`///` doc comment restating this prompt's contract belongs only on a public item,
the public types, their public fields, the public enum variants, and the public
functions, where it earns its place. The private helper functions and private
constants of this module, the price table included, carry no doc comment. Beyond
the module summary and these public-item doc comments the code carries no
commentary of any kind.
