# Store object model: strict serde types for module-state, event, and snapshot

This module defines the strict, canonical-JSON serde types for the three
provenance and state object kinds of the NAPL content-addressed store:
`module-state`, `event`, and `snapshot`. It defines the distinguished unknown
state sentinel that a state reference may hold, the full set of event kinds
including the migrated `legacy` kind, and the non-advancing outcome rule that a
failed or interrupted step obeys. It is pure: no filesystem, no I/O, no clocks, no
randomness. Bring in `serde` and `serde_json`.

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
  bundle blob's hash).
- `RewordFields`: `verdict: String` (`verdict`), `batch_id: String` (`batchId`),
  `bundle: String` (`bundle`, the bundle blob's hash).
- `ReconcileFields`: `drift_summary: String` (`driftSummary`), `amendment_bundle:
  String` (`amendmentBundle`, the amendment bundle blob's hash).
- `MoveFields`: `context: String` (`context`, the location-heal context).
- `DerivationFields`: `derivation: String` (`derivation`, which derivation, for
  example `mapl` or `ir`), `outcome: DerivationOutcome` (`outcome`), `attempts:
  u32` (`attempts`), `error: String` (`error`, defaulting to the empty string when
  absent), `diagnostic: Option<String>` (`diagnostic`, skipped when `None`, the
  diagnostic blob's hash on failure).
- `AuditFields`: `noop: bool` (`noop`, the expected-no-op assertion result, true
  when the code-side bundle was empty).
- `RevertFields`: `reason: String` (`reason`, why the revert was made; the what is
  captured by the event's state fields).
- `LegacyFields`: `original_line: String` (`originalLine`, the hash of the blob
  holding the original journal line verbatim), `classification:
  LegacyClassification` (`classification`).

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
field, an unknown field inside the payload's `fields`, an unknown `kind` token, an
unknown mode, outcome, or classification token, a value of the wrong JSON type),
then apply these semantic checks, returning the first failure:

- `module` must be non-empty, else `StoreObjectError::EmptyModule`.
- `ordinal` must be at least 1, else `StoreObjectError::InvalidOrdinal`.
- Every hash-typed reference must be a well-formed object name (sixty-four
  lowercase hex): each entry of `parents`; each `Some(StateRef::State(_))` among
  `state_before` and `state_after` (the `Unknown` sentinel and `None` are exempt);
  and the payload's hash fields (`taskBundle`; `bundle`; `amendmentBundle`; a
  present `diagnostic`; `originalLine`). Any malformed hash fails as
  `StoreObjectError::MalformedHash`.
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
  `taskBundle` = `H4`. Its envelope is `napl-store event v1 499\n` followed by its
  canonical bytes; its object name is
  `dc807c63cc0b542fde0132415814a66183931ce2b7334662dc8fb3810948ae9f`.
- **EV_LEGACY**: an `Event` with `parents` = `[]`, `module` = `greeting`, `target`
  = `None`, `ordinal` = 1, `timestamp` = `2026-07-25T00:00:00Z`, `engine` = `""`,
  `state_before` = `Some(Unknown)`, `state_after` = `Some(Unknown)`, and payload
  `Legacy` with `originalLine` = `H5` and `classification` = `MissingPrefix`. Its
  object name is
  `fba5e4f9532e4dd01d1f9571b46afafced354533db1730806acb703643fd05f4`.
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
unknown target-artifacts field, and the unknown root-entry field), every case that
expects `MalformedHash`, every case that expects `EmptyKey`, every case that
expects `NonAdvancingOutcome`, and every integer-width boundary case that is
accepted (the ordinal at the largest u64, the attempts at the largest u32, and the
seq at the largest u64), gets its own dedicated test whatever shared loop may also
exist as an extra. Each integer-width boundary case pins its exact literal integer
in its own test: `18446744073709551615` for a largest-u64 field accepted,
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

Each round-trip-equal case builds its own named fixture, serializes it, recovers it
through the matching validator, and asserts the recovered value equals the original
verbatim, never weakening that equality into a mere `is_ok` acceptance and never
substituting a lighter or neighboring fixture. These cases are the MS_RICH
round-trip, the EV_LEGACY round-trip that preserves both `unknown` state sentinels,
the two-parent merge-snapshot round-trip, and the six event round-trips, one
dedicated test each with the case's literal values copied verbatim:

- the reword round-trip builds a reword event with `verdict` = `approved`, `batchId`
  = `H1`, and `bundle` = `H4`;
- the reconcile round-trip builds a reconcile event with `driftSummary` = `one file`
  and `amendmentBundle` = `H4`;
- the move round-trip builds a move event with `context` = `relocated greeting.rs`;
- the audit round-trip builds an audit event with `noop` = `true`;
- the revert round-trip builds a revert event with `reason` = `superseded by newer
  gen`;
- the derivation round-trip builds a derivation event with `derivation` = `mapl`,
  `outcome` = `ok`, `attempts` = `1`, `error` the empty string, and `diagnostic`
  absent.

None of these six round-trip cases is discharged by the like-named payload-kind tag
case: a tag case that only inspects the serialized `kind` token, and that carries
its own unrelated field values such as `accepted`, `batch-1`, `one file drifted`,
`src/greeting.rs`, or `bad gen`, is a separate case and never stands in for the
round-trip case that owns these literal values. The two-parent merge-snapshot
round-trip builds a snapshot with `parents` = `[H6, H7]`, `seq` = `6`, and one root
entry `greeting`, serializes it, recovers it through `validate_snapshot`, and
asserts the recovered snapshot equals the original, preserving both parents and the
`seq` value `6`; it never keeps SNAP's single parent or its `seq` value `5`, and
never weakens the equality into an `is_ok` check.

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
  EV_GEN, the unknown snapshot top-level field on SNAP, and the unknown root-entry
  field on SNAP) each insert the key named `bogus` with the integer value `1`, exactly
  `"bogus": 1`, never a renamed key such as `extra` and never a restyled value such as
  the string `"nope"`; the unknown snapshot top-level field inserts `"bogus": 1` at
  the top level of SNAP and is a separate case from the unknown root-entry field,
  which instead inserts `"bogus": 1` inside SNAP's one root entry, and neither
  discharges the other;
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
payload-fields case, which puts `"bogus": 1` inside the `fields` object instead.
Any further fixture beyond this suite lives in its own separately named supplemental
test rather than riding along inside a suite case's test; additional tests are
welcome once every case has its dedicated test, but they never replace or subsume a
suite case.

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
discharges the root-entry extra-field case, the two-parent merge round-trip never
reuses SNAP's single parent or its `seq` value `5`, the three-parent rejection uses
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
constants of this module carry no doc comment. Beyond the module summary and these
public-item doc comments the code carries no commentary of any kind.
