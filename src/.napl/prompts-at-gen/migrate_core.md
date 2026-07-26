# Migrate core: the audit classifier, the sanction report, and the migration plan

This module is the pure brain of the one-shot ledger migration. It reads the legacy
`journal.jsonl` as data, classifies how faithfully each file's history can be
reconstructed, renders the human-facing audit report the maintainer sanctions
before any live migration, and assembles the content-addressed objects that the
migrated store is built from. It does all of this with no filesystem, no clock, and
no randomness: every input is handed in, every output is a value, and the same
inputs always produce the same bytes. The command shell that reads and writes files
lives in the sibling `migrate_io` module; nothing here touches disk.

Bring in `serde` and `serde_json`.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned
by the toolchain, leave it alone. Create this module as its own member crate in a
subdirectory named `migrate_core/`: `migrate_core/Cargo.toml` (package name
`migrate_core`) and `migrate_core/src/lib.rs`. Touch nothing outside
`migrate_core/`. Ensure `cargo test` passes from the workspace root before
finishing.

## Builds on two modules of this workspace

This crate composes on two generated sibling crates. Use each one's public API, do
not reimplement its types or logic, and do not depend on any hand-written crate. Do
not bring in the `sha2` crate directly; all hashing goes through `store_hash`.

- **`store_hash`** (`../store_hash`) supplies the typed envelope framing, the
  canonical JSON encoding, and the SHA-256 object naming. It uses
  `store_hash::ObjectKind` (the variants `ObjectKind::Blob`, `ObjectKind::Event`,
  `ObjectKind::ModuleState`, and `ObjectKind::Snapshot`),
  `store_hash::canonical_json(value: &serde_json::Value) -> Vec<u8>`,
  `store_hash::envelope_bytes(kind: store_hash::ObjectKind, payload: &[u8]) ->
  Vec<u8>`, and `store_hash::object_name(kind: store_hash::ObjectKind, payload:
  &[u8]) -> String`. This module never reimplements canonical JSON, envelope
  framing, or hashing; it calls `store_hash` for all four.
- **`store_objects`** (`../store_objects`) supplies the provenance object types and
  the naming functions over them. It uses `store_objects::ModuleState`,
  `store_objects::TargetArtifacts`, `store_objects::StateRef` (the variants
  `StateRef::State(String)` and `StateRef::Unknown`), `store_objects::Event`,
  `store_objects::EventPayload` (the variant `EventPayload::Legacy`),
  `store_objects::LegacyFields` (public fields `original_line: String` serde
  `originalLine`, and `classification: store_objects::LegacyClassification`),
  `store_objects::LegacyClassification` (the variants `Exact`, `MissingPrefix`,
  `InconsistentBefore`, `InconsistentAfter`, `Unreconstructable`, serializing to the
  wire tokens `exact`, `missing-prefix`, `inconsistent-before`,
  `inconsistent-after`, and `unreconstructable`), `store_objects::Snapshot`, and
  `store_objects::RootEntry` (public fields `module_state: String` serde
  `moduleState`, and `event_head: String` serde `eventHead`). This module reuses
  `store_objects::LegacyClassification` as its own classification result type, and
  it does not define a second classification enum. A built object's name is obtained
  through `store_objects::module_state_object_name`,
  `store_objects::event_object_name`, and `store_objects::snapshot_object_name`, and
  those names must equal the names this module frames through `store_hash` over the
  same canonical payload.

The legacy classification wire tokens are frozen by `store_objects`; this module
never spells them itself except where the audit report renders them as text, and
those report spellings are exactly those five tokens.

## Content hashes are plain strings

Every content hash, whether a legacy file hash out of the journal or a
content-addressed object name, is carried as a `String`, never a newtype. A legacy
file hash and an object name are both sixty-four lowercase hexadecimal characters
(`0` through `9`, `a` through `f`), but this module compares them only for equality
and never recomputes a legacy file hash: the journal's `hashBefore` and `hashAfter`
are authoritative recorded values, and reconstructing historical file content is
impossible (the working tree holds only the latest content), so classification is a
pure comparison of recorded hashes and the current file hash, never a patch
application.

## The parsed journal

A legacy journal is a sequence of newline-delimited JSON lines. Only the fields that
classification needs are read; every other field is ignored, and the untouched line
text is preserved verbatim for its blob. Expose a public struct `FileStep`
(deriving `Debug`, `Clone`, `PartialEq`, `Eq`) with public fields `path: String`,
`hash_before: Option<String>`, and `hash_after: Option<String>`: one file's recorded
before and after hashes in one entry, each `None` when the journal recorded JSON
`null` (a creation has a `None` before; a deletion has a `None` after).

Expose a public struct `JournalEntry` (deriving `Debug`, `Clone`, `PartialEq`,
`Eq`) with public fields `line: u64` (the one-based line number in the file), `gen:
u64`, `module: String`, `target: Option<String>`, `files: Vec<FileStep>`, and `raw:
String` (the line's exact original text, without its terminating newline). Expose a
public struct `CorruptLine` (same derives) with public fields `line: u64` and `raw:
String`.

Expose a public struct `ParsedJournal` (same derives) with public fields `entries:
Vec<JournalEntry>` and `corrupt: Vec<CorruptLine>`, both in ascending line order.
Expose `parse_journal(text: &str) -> ParsedJournal`. Split `text` on the newline
character into lines numbered from one; a trailing empty line produced by a final
newline is not a line and is dropped, and an entirely empty input yields an empty
journal. For each line, attempt to read it as a JSON object carrying an integer
`gen`, a non-empty string `module`, and an array `files` whose every element is an
object with a string `path` and both a `hashBefore` field and a `hashAfter` field,
each present and carrying either JSON `null` or a string. Both hash fields must be
present: presence is required and an absent field is never coerced to `null`. A JSON
`null` is a legitimate recorded value that a present field carries, a `None` before
marking a creation and a `None` after marking a deletion, but a file element that
omits either `hashBefore` or `hashAfter` entirely fails the shape check, because a
step whose before or after was never recorded cannot be verified and must not pass as
a creation or a deletion. A line meeting that shape becomes a `JournalEntry` (its
`target` taken from a string `target` field when present, otherwise `None`; its
`raw` the verbatim line text); any line that is not valid JSON, is not a JSON
object, or fails any of those shape checks, including a file element that omits
either hash field, becomes a `CorruptLine`, which the audit counts and reports as
`unreconstructable` under its `line:` key like every other corrupt line. Unknown extra
fields on the object or on a file element are ignored, never a parse failure: the
real ledger carries `timestamp`, `promptHash`, `promptDiff`, `mode`, and per-file
`patch` fields this module does not read.

## The five classifications

A **path chain** is every recorded step for one file path across the whole journal,
in ascending `gen` order. Expose a public struct `ChainStep` (deriving `Debug`,
`Clone`, `PartialEq`, `Eq`) with public fields `gen: u64`, `hash_before:
Option<String>`, and `hash_after: Option<String>`.

Expose `classify_chain(steps: &[ChainStep], current_hash: Option<&str>) ->
store_objects::LegacyClassification`. The `steps` are already in ascending `gen`
order and non-empty. The result is the worst condition that holds, under the
severity order `Exact` (least severe), then `MissingPrefix`, then
`InconsistentBefore`, then `InconsistentAfter`, then `Unreconstructable` (most
severe). A path chain never returns `Unreconstructable`; that classification is
reserved for corrupt lines, which carry no parseable path. Compute the result by
starting at `Exact` and taking the worse of the running result and each condition
that applies:

- **MissingPrefix** applies when the first step's `hash_before` is not `None`: the
  chain begins mid-history, its creating prefix removed from the ledger (this is the
  surgical-removal scar's expected shape, accepted and documented).
- **InconsistentBefore** applies when some step after the first has a `hash_before`
  that is not equal to the immediately preceding step's `hash_after`: an internal
  linkage break.
- **InconsistentAfter** applies when the last step's `hash_after` is not equal to
  `current_hash` (comparing an `Option`, so a recorded `None` terminal matches a
  `None` current, and any mismatch, including present-versus-absent, applies): the
  ledger's final recorded state disagrees with the file on disk now.

When none of these applies the chain is `Exact`: it begins at a creation, links
step to step, and ends at the current file. Taking the worse of the applicable
conditions means a chain that both begins mid-history and ends disagreeing with the
current file classifies as `InconsistentAfter`, the more severe of the two.

Expose `classification_severity(classification: store_objects::LegacyClassification)
-> u8`, returning `0` for `Exact`, `1` for `MissingPrefix`, `2` for
`InconsistentBefore`, `3` for `InconsistentAfter`, and `4` for `Unreconstructable`,
the total severity order the classifier and the abort comparison both use.

## The audit result and its report

Expose a public struct `AuditResult` (deriving `Debug`, `Clone`, `PartialEq`,
`Eq`) with public fields `entries: u64` (the count of parseable entries),
`corrupt_lines: Vec<u64>` (the one-based line numbers of corrupt lines, ascending),
and `chains: std::collections::BTreeMap<String, store_objects::LegacyClassification>`
(each distinct path mapped to its chain classification; a `BTreeMap` so paths are in
sorted order).

Expose `audit(journal: &ParsedJournal, current_hashes:
&std::collections::BTreeMap<String, String>) -> AuditResult`. Group every entry's
`files` by `path` into path chains, each chain's steps built from the entries in
ascending `gen` order, and classify each chain with `classify_chain` against the
path's current hash (looked up in `current_hashes`, absent meaning `None`). The
`corrupt_lines` are the corrupt lines' numbers, and `entries` is the count of
parseable entries.

Expose `render_audit_report(result: &AuditResult) -> String`, the maintainer's
sanction artifact, deterministic and fully sorted. The exact grammar, every literal
byte-for-byte:

- The first line is exactly `napl migrate audit v1`.
- Then `entries ` followed by the decimal `entries` count.
- Then `corrupt-lines ` followed by the decimal count of `corrupt_lines`.
- Then `chains ` followed by the decimal total chain count, which is the number of
  distinct path chains plus the number of corrupt lines.
- Then the five per-classification count lines, in the fixed order `exact`,
  `missing-prefix`, `inconsistent-before`, `inconsistent-after`,
  `unreconstructable`, each the wire token, a space, and the decimal count of chains
  in that class. The `unreconstructable` count is the number of corrupt lines, since
  only corrupt lines are unreconstructable; the other four count path chains. These
  five counts sum to the total chain count.
- Then one blank line.
- Then the anomaly lines, one per non-`exact` chain, each a classification wire
  token, a space, and the chain's key: a path chain's key is its path, and a corrupt
  line's key is `line:` followed by its one-based line number. All anomaly lines are
  sorted together by ascending byte order of the full rendered line.
- Then the final line, exactly `verdict clean` when there are no anomaly lines and
  exactly `verdict anomalies` when there is at least one.

Every line, including the last, is terminated by a single newline, so the report
ends in a newline. Lines are joined by single newlines and there is exactly one
blank line, the one before the anomalies. An all-`exact` journal with no corrupt
lines renders the blank line immediately followed by `verdict clean`.

## Building the migration objects

Migration turns the ledger into content-addressed objects. Expose a public struct
`StagedObject` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`) with public fields
`name: String` (the object's SHA-256 name) and `envelope: Vec<u8>` (its full
envelope bytes, ready to write). Every builder frames its payload through
`store_hash` and returns a `StagedObject` whose `name` equals the matching
`store_objects` naming function over the same value.

- Expose `line_blob(raw_line: &str) -> StagedObject`: a `blob` whose payload is the
  exact UTF-8 bytes of `raw_line` (the verbatim original journal line, no trailing
  newline). Its `envelope` is `store_hash::envelope_bytes(ObjectKind::Blob, bytes)`
  and its `name` is `store_hash::object_name(ObjectKind::Blob, bytes)`. A blob's
  payload is raw bytes, never canonical JSON.
- Expose `legacy_event(module: &str, target: Option<&str>, ordinal: u64,
  classification: store_objects::LegacyClassification, original_line: &str,
  timestamp: &str, parents: Vec<String>) -> store_objects::Event`. It builds the
  legacy event for one journal line: `parents` as given (the module's prior legacy
  event names, empty at the module's first legacy event); `module` as given; `target`
  as given; `ordinal` as given (the entry's `gen`); `timestamp` as given (the entry's
  own recorded timestamp, so no clock is read); `engine` the empty string (a legacy
  entry named no engine); `state_before` and `state_after` each
  `Some(store_objects::StateRef::Unknown)`, the unknown sentinel, because no
  historical module-state can be reconstructed; and `payload`
  `store_objects::EventPayload::Legacy(store_objects::LegacyFields { original_line:
  original_line.to_string(), classification })`, where `original_line` is the name
  of the line's verbatim blob.
- Expose `event_object(event: &store_objects::Event) -> StagedObject`: serialize the
  event to a `serde_json::Value`, frame its canonical payload through `store_hash`
  under `ObjectKind::Event`, and return the `StagedObject`. Its `name` equals
  `store_objects::event_object_name(event)`.
- Expose `module_state_object(state: &store_objects::ModuleState) -> StagedObject`:
  the same framing under `ObjectKind::ModuleState`; its `name` equals
  `store_objects::module_state_object_name(state)`.
- Expose `snapshot_object(snapshot: &store_objects::Snapshot) -> StagedObject`: the
  same framing under `ObjectKind::Snapshot`; its `name` equals
  `store_objects::snapshot_object_name(snapshot)`.

## The staged store

Expose a public struct `StagedStore` (deriving `Debug`, `Clone`, `PartialEq`,
`Eq`) with public fields `objects: std::collections::BTreeMap<String, Vec<u8>>`
(every object to write, keyed by name to its envelope bytes, so duplicate names
collapse to one entry and iteration is sorted) and `head: String` (the name of the
final snapshot, the value the store's `HEAD` is set to).

Expose `build_staged_store(journal: &ParsedJournal, audit: &AuditResult, seeds:
&std::collections::BTreeMap<String, store_objects::ModuleState>, genesis_parent:
&str) -> StagedStore`. It assembles, in this order:

- For every parseable entry, in file order, a verbatim line blob (`line_blob` over
  the entry's `raw`) and one legacy event. The event's classification is the worst
  classification among the entry's file paths, read from `audit.chains` under the
  severity order (an entry touching no files, or only paths absent from
  `audit.chains`, takes `Exact`). Its `original_line` is that entry's line blob name.
  Its `parents` chain per module: an entry's legacy event lists the immediately
  preceding legacy event name for the same `module`, so each module forms one linear
  event chain in `gen` order; the first entry of a module has empty `parents`. Each
  event is framed through `event_object` and inserted into `objects`; the last
  event name for each module is that module's event head.
- For every corrupt line, a verbatim line blob and one legacy event whose module and
  ordinal cannot be read from the line: such an event is not emitted into any
  module's chain, and the corrupt line's verbatim blob is still inserted into
  `objects` so nothing is lost. Corrupt lines contribute no root-map entry.
- For every module present in `seeds`, the seeded module-state (built by the caller
  from the current working files) framed through `module_state_object` and inserted
  into `objects`, and a `store_objects::RootEntry` whose `module_state` is that
  object's name and whose `event_head` is the module's last legacy event name.
- One final `store_objects::Snapshot` whose `parents` is the single-element vector
  `[genesis_parent.to_string()]`, whose `seq` is the greatest entry `gen` in the
  journal (or one when the journal has no entries), and whose `root` is the sorted
  map of module name to root entry. It is framed through `snapshot_object`, inserted
  into `objects`, and its name is the `StagedStore`'s `head`.

The `genesis_parent` is a parameter, never invented here: it is the name of the
absent parent that marks the genesis boundary, and its production value is supplied
by the caller. The whole assembly is deterministic given its inputs.

## The abort comparison

`napl migrate` refuses to proceed when the live ledger has drifted worse than the
report the maintainer sanctioned. Expose a public enum `MigrateDecision` (deriving
`Debug`, `Clone`, `PartialEq`, `Eq`) with exactly `MigrateDecision::Proceed` and
`MigrateDecision::Abort(Vec<String>)`, the abort carrying the offending keys in
ascending byte order.

Expose `compare_to_sanctioned(current: &AuditResult, sanctioned: &AuditResult) ->
MigrateDecision`. A key is offending when the current audit is worse there than the
sanctioned audit allows:

- For each path in `current.chains`, its classification's severity is compared to
  the same path's severity in `sanctioned.chains`; a path absent from
  `sanctioned.chains` is treated as sanctioned `Exact` (severity zero). The path is
  offending when its current severity is strictly greater than its sanctioned
  severity. Its key is the path.
- For each corrupt line number in `current.corrupt_lines` that is not in
  `sanctioned.corrupt_lines`, that line is offending. Its key is `line:` followed by
  the number.

When there are no offending keys the decision is `Proceed`; otherwise it is
`Abort` carrying the offending keys sorted ascending by byte order. A current audit
no worse than the sanctioned one at every key proceeds even when both carry the same
anomalies, because the sanctioned report already accepted them.

## Fixtures the tests pin

The classification fixtures are chains with their current hash. Write the
sixty-four-character hashes as the digit or letter repeated, so `A64` is the letter
`a` sixty-four times, and likewise `B64`, `D64`, `E64`, `F64`, `H1_64` the digit
`1`, `H2_64` the digit `2`, `H9_64` the digit `9`, and `ZERO64` the digit `0`.

- `CH_EXACT_CREATE`: one step `{ gen 1, before None, after A64 }`, current
  `Some(A64)`.
- `CH_EXACT_MULTI`: steps `{ gen 1, before None, after H1_64 }` then `{ gen 2,
  before H1_64, after H2_64 }`, current `Some(H2_64)`.
- `CH_MISSING_PREFIX`: one step `{ gen 5, before E64, after B64 }`, current
  `Some(B64)`.
- `CH_INCONSIST_BEFORE`: steps `{ gen 1, before None, after H1_64 }` then `{ gen 2,
  before H9_64, after H2_64 }`, current `Some(H2_64)`.
- `CH_INCONSIST_AFTER`: one step `{ gen 1, before None, after H1_64 }`, current
  `Some(H2_64)`.
- `CH_MISSING_PREFIX_AND_AFTER`: one step `{ gen 5, before E64, after B64 }`,
  current `Some(F64)`. Both the missing-prefix start and the terminal mismatch
  apply, and the worse `InconsistentAfter` wins.

The parse fixtures are single lines:

- `LINE_VALID`:
  `{"gen":1,"module":"greeting","target":"rust","files":[{"path":"g.rs","hashBefore":null,"hashAfter":"H2_64"}]}`
  with `H2_64` written out, parsing to gen `1`, module `greeting`, target `rust`,
  one path `g.rs`.
- `LINE_CORRUPT_JSON`: the text `{ this is not valid json`, not valid JSON.
- `LINE_CORRUPT_SHAPE`: `{"gen":"one","module":"greeting"}`, valid JSON but with a
  non-integer `gen` and no `files`.
- `LINE_EXTRA_FIELDS`:
  `{"gen":3,"timestamp":"2026-07-24T00:00:00.000Z","module":"greeting","target":"rust","promptHash":"H1_64","promptDiff":"","mode":"full","files":[{"path":"g.rs","patch":"@@ -0,0 +1 @@\n+x","hashBefore":null,"hashAfter":"H2_64"}]}`
  with the hashes written out, parsing to gen `3`, module `greeting`, one path
  `g.rs`, its extra `timestamp`, `promptHash`, `promptDiff`, `mode`, and per-file
  `patch` fields ignored.
- `LINE_MISSING_BEFORE`:
  `{"gen":1,"module":"greeting","target":"rust","files":[{"path":"g.rs","hashAfter":"H2_64"}]}`
  with `H2_64` written out: valid JSON of otherwise the right shape, except its one
  file element omits the `hashBefore` field entirely rather than recording an explicit
  `null`, so the line fails the shape check and is a corrupt line, never a creation.
- `LINE_MISSING_AFTER`:
  `{"gen":1,"module":"greeting","target":"rust","files":[{"path":"g.rs","hashBefore":"H1_64"}]}`
  with `H1_64` written out: the same, its one file element omitting the `hashAfter`
  field entirely, so the line is a corrupt line, never a deletion.
- `LINE_NULL_BEFORE`:
  `{"gen":1,"module":"greeting","files":[{"path":"c.rs","hashBefore":null,"hashAfter":"A64"}]}`
  with `A64` written out: an explicit `null` `hashBefore` present alongside a string
  `hashAfter`, parsing to gen `1`, module `greeting`, one path `c.rs`, whose one
  `FileStep` has `hash_before` `None` (a valid creation) and `hash_after` `Some` of
  `A64`.
- `LINE_NULL_AFTER`:
  `{"gen":1,"module":"greeting","files":[{"path":"d.rs","hashBefore":"A64","hashAfter":null}]}`
  with `A64` written out: a string `hashBefore` present alongside an explicit `null`
  `hashAfter`, parsing to gen `1`, module `greeting`, one path `d.rs`, whose one
  `FileStep` has `hash_before` `Some` of `A64` and `hash_after` `None` (a valid
  deletion).

The report fixtures are whole journals with their current-hash map. `JRN_CLEAN` is
these two lines, module `m`, target `rust`:

- line 1
  `{"gen":1,"module":"m","target":"rust","files":[{"path":"a.rs","hashBefore":null,"hashAfter":"A64"}]}`
- line 2
  `{"gen":2,"module":"m","target":"rust","files":[{"path":"b.rs","hashBefore":null,"hashAfter":"B64"}]}`

with current hashes `{ a.rs: A64, b.rs: B64 }`, rendering the pinned clean report.
`JRN_MIXED` is these six lines with current hashes `{ a.rs: A64, b.rs: B64, c.rs:
H2_64, d.rs: F64 }`:

- line 1
  `{"gen":1,"module":"m","target":"rust","files":[{"path":"a.rs","hashBefore":null,"hashAfter":"A64"}]}`
  (a.rs exact)
- line 2
  `{"gen":2,"module":"m","target":"rust","files":[{"path":"b.rs","hashBefore":"E64","hashAfter":"B64"}]}`
  (b.rs missing-prefix)
- line 3
  `{"gen":3,"module":"m","target":"rust","files":[{"path":"c.rs","hashBefore":null,"hashAfter":"H1_64"}]}`
- line 4
  `{"gen":4,"module":"m","target":"rust","files":[{"path":"c.rs","hashBefore":"H9_64","hashAfter":"H2_64"}]}`
  (c.rs inconsistent-before, because `H9_64` is not the prior `H1_64`)
- line 5
  `{"gen":5,"module":"m","target":"rust","files":[{"path":"d.rs","hashBefore":null,"hashAfter":"D64"}]}`
  (d.rs inconsistent-after, because the terminal `D64` is not the current `F64`)
- line 6 the text `{ this is not valid json` (corrupt, `line:6`)

with all sixty-four-character hashes written out in full.

The object fixtures pin bytes and names. `LINE_A` is the verbatim line
`{"gen":1,"module":"greeting","target":"rust","files":[{"path":"g.rs","hashBefore":null,"hashAfter":"H2_64"}]}`
with `H2_64` written out, whose blob envelope is `napl-store blob v1 168\n` followed
by that line and whose name is
`ed2f545b2702bcc01d9d013e8c0719e330c176c7729b6fe6b73c0f4310a35360`. `LEG_MISSING`
is the legacy event `legacy_event("greeting", None, 1,
LegacyClassification::MissingPrefix, H5_64, "2026-07-25T00:00:00Z", [])` where
`H5_64` is the digit `5` sixty-four times, canonicalizing to its pinned bytes and
naming itself `fba5e4f9532e4dd01d1f9571b46afafced354533db1730806acb703643fd05f4`.
`LEG_EXACT` is `legacy_event("greeting", Some("rust"), 2,
LegacyClassification::Exact, ed2f...5360, "2026-07-25T00:00:00Z", [fba5...05f4])`
whose `original_line` is the `LINE_A` blob name and whose one parent is the
`LEG_MISSING` name, canonicalizing to its pinned bytes and naming itself
`65407002b376af4c707dbab5e9a668c743cffb1bd14ef427ca64cf49be8c4fff`.

`MS_SEED` is the module-state with `prompt_blob` the digit `1` repeated,
`block_index` the digit `2` repeated, `mapl` `Some` of the digit `5` repeated, `ir`
`None`, and one target `rust` whose `generated_tree` is the digit `3` repeated and
`attribution` is `Some` of the digit `4` repeated, canonicalizing to its pinned
bytes and naming itself
`e4351cea324d75b2362a7321008ddc4d9b98b0ea13f57650445dab61bb0aa272`. `SNAP` is the
snapshot with `parents` the single element `ZERO64` (the genesis-parent placeholder,
the digit `0` sixty-four times), `seq` `2`, and one root entry for `greeting` whose
`module_state` is the `MS_SEED` name and whose `event_head` is the `LEG_EXACT` name,
canonicalizing to its pinned bytes and naming itself
`8157965a4ea89aff71b226fffc08298376f1cbe6e2b113b7d3b34c5ff7a0e845`.

`STAGED_GREETING` is `build_staged_store` over a two-entry journal for module
`greeting`. Its first entry is the line
`{"gen":1,"module":"greeting","files":[{"path":"f.rs","hashBefore":"E64","hashAfter":"B64"}]}`
(gen `1`, no `target`, a missing-prefix `f.rs` step) and its second entry is the
`LINE_A`-shaped line
`{"gen":2,"module":"greeting","target":"rust","files":[{"path":"g.rs","hashBefore":null,"hashAfter":"H2_64"}]}`
(gen `2`, `target` `rust`), which differs from `LINE_A` only in its `gen`; both lines
have `E64`, `B64`, and `H2_64` written out in full and neither records a `timestamp`.
The `seeds` map holds `greeting` mapped to `MS_SEED`, the `audit` marks `f.rs`
`MissingPrefix` and `g.rs` `Exact`, and `genesis_parent` is `ZERO64`. The first
entry's legacy event takes `ordinal` `1`, empty `parents`, no `target`,
`MissingPrefix`, `original_line` the first line's blob name, and, the entry having
recorded no timestamp, the empty-string `timestamp`; the second entry's legacy event
takes `ordinal` `2`, that first event's name as its one parent, `target` `rust`,
`Exact`, `original_line` the second line's blob name, and the empty-string
`timestamp`; the second event is the module's event head. The `greeting` root entry
names `MS_SEED` and that event head, `seq` is `2`, and the staged store's `head` is
`8e640fcf87640f7432fa44c8e44b81686ad4b6c67dccebe573c463d7fb8172c0`.

The abort fixtures are pairs of audit results. `CMP_SAME` has current and sanctioned
both mapping `c.rs` to `InconsistentBefore` with no corrupt lines, so it proceeds.
`CMP_WORSE` has sanctioned mapping `c.rs` to `InconsistentBefore` and current
mapping `c.rs` to `InconsistentAfter`, so it aborts naming `c.rs`. `CMP_NEW_CORRUPT`
has current carrying corrupt line `4` that the sanctioned baseline does not, so it
aborts naming `line:4`. `CMP_NEW_ANOMALY` has sanctioned with no entry for `b.rs`
(treated as `Exact`) and current mapping `b.rs` to `MissingPrefix`, so it aborts
naming `b.rs`.

## Test and code discipline

The frontmatter test suite is a contract, not a sketch. Each case in it is realized
by its own dedicated test function that exercises only that case, so the number of
dedicated tests is at least the number of frontmatter cases. Never fold two or more
cases into one shared test, and a single test that loops over a table of inputs never
counts as the dedicated test any of those inputs requires: such a combined test may
exist only as an extra. Cases that differ only in their input while sharing an
expected shape are still distinct cases, each owed its own dedicated test.

Enumerate the case families by name, each owed its own dedicated verbatim test. The
classification cases: `CH_EXACT_CREATE`, `CH_EXACT_MULTI`, `CH_MISSING_PREFIX`,
`CH_INCONSIST_BEFORE`, `CH_INCONSIST_AFTER`, and the worse-of case
`CH_MISSING_PREFIX_AND_AFTER`, plus the severity-order case, each its own test. The
parse cases: `LINE_VALID`, `LINE_CORRUPT_JSON`, `LINE_CORRUPT_SHAPE`,
`LINE_EXTRA_FIELDS`, `LINE_MISSING_BEFORE`, `LINE_MISSING_AFTER`, `LINE_NULL_BEFORE`,
and `LINE_NULL_AFTER`, each its own test, where the corrupt cases are distinct (one
not JSON at all, one JSON of the wrong shape, one omitting `hashBefore`, one omitting
`hashAfter`) and none discharges another, and the two null cases are distinct from
the two missing cases because an explicit `null` is a valid recorded value while an
absent field is a shape failure. The
report cases: the `JRN_CLEAN` byte-pinned report and the `JRN_MIXED` byte-pinned
report, each its own test. The object cases: the `LINE_A` blob envelope-and-name
case, the `LEG_MISSING` canonical-and-name case, the `LEG_EXACT` canonical-and-name
case, the `MS_SEED` canonical-and-name case, and the `SNAP` canonical-and-name case,
each its own test. The staged-store head case `STAGED_GREETING`, its own test. The
abort cases: `CMP_SAME`, `CMP_WORSE`, `CMP_NEW_CORRUPT`, and `CMP_NEW_ANOMALY`, each
its own test.

Inside a case's dedicated test, hand the code exactly the fixture that case gives,
byte for byte, and assert its pinned expectation verbatim: no shorter or more
convenient stand-in, no re-derivation of a value the case pins as a literal, and no
weakening of a pinned equality into an inequality-only or recomputed check. The
byte-pinned cases assert their exact literals. The `JRN_CLEAN` report equals
`napl migrate audit v1` then a newline, `entries 2`, `corrupt-lines 0`, `chains 2`,
`exact 2`, `missing-prefix 0`, `inconsistent-before 0`, `inconsistent-after 0`,
`unreconstructable 0`, a blank line, and `verdict clean`, each followed by one
newline. The `JRN_MIXED` report equals `napl migrate audit v1`, `entries 5`,
`corrupt-lines 1`, `chains 5`, `exact 1`, `missing-prefix 1`, `inconsistent-before
1`, `inconsistent-after 1`, `unreconstructable 1`, a blank line, then the sorted
anomaly lines `inconsistent-after d.rs`, `inconsistent-before c.rs`, `missing-prefix
b.rs`, `unreconstructable line:6`, then `verdict anomalies`, each followed by one
newline. Obtain report bytes from `render_audit_report` and compare to the literal;
obtain a blob envelope from `line_blob(...).envelope` and its name from
`line_blob(...).name`; obtain a canonical payload by framing the built value through
`store_hash` and compare to the literal; obtain an object name from the builder's
`StagedObject` `name` and, separately in the same test, assert it equals the matching
`store_objects` naming function over the same value, so the two naming paths are
pinned to agree.

The classification tests assert the exact `store_objects::LegacyClassification`
variant, never a mere boolean: `CH_EXACT_CREATE` and `CH_EXACT_MULTI` assert
`Exact`; `CH_MISSING_PREFIX` asserts `MissingPrefix`; `CH_INCONSIST_BEFORE` asserts
`InconsistentBefore`; `CH_INCONSIST_AFTER` and `CH_MISSING_PREFIX_AND_AFTER` assert
`InconsistentAfter`. The `CH_MISSING_PREFIX_AND_AFTER` test never asserts
`MissingPrefix`, proving the worse condition wins. The severity-order test asserts
`classification_severity` is strictly increasing across `Exact`, `MissingPrefix`,
`InconsistentBefore`, `InconsistentAfter`, `Unreconstructable`, the exact values `0`,
`1`, `2`, `3`, `4`. The parse tests assert the exact parsed fields for a valid line
and that a corrupt line lands in `corrupt` with its verbatim `raw`, never a weakened
`is_ok`. The `LINE_MISSING_BEFORE` and `LINE_MISSING_AFTER` tests each assert their
line lands in `corrupt` with its verbatim `raw`, proving an absent hash field is a
corrupt line rather than a creation or a deletion. The `LINE_NULL_BEFORE` and
`LINE_NULL_AFTER` tests each assert the parsed `FileStep`'s exact `hash_before` and
`hash_after` `Option` variants, `None` for the field recorded as `null` and `Some` of
the recorded hash for the other, proving an explicit `null` remains a valid creation
or deletion step and is never confused with an absent field. The abort tests assert the exact `MigrateDecision` including the offending
key vector verbatim and in sorted order: `CMP_SAME` asserts `Proceed`; `CMP_WORSE`
asserts `Abort` carrying exactly `["c.rs"]`; `CMP_NEW_CORRUPT` asserts `Abort`
carrying exactly `["line:4"]`; `CMP_NEW_ANOMALY` asserts `Abort` carrying exactly
`["b.rs"]`. Never assert only that the decision is an abort while ignoring its keys.

The named-substitution prohibitions for this module's confusable tokens are strict.
Never write `missing-prefix` where a case pins `inconsistent-before`, nor
`inconsistent-before` where a case pins `inconsistent-after`, nor `exact` where a
case pins any anomaly token, nor the reverse of any of these; each classification
token is transcribed exactly as its case names it, and the five are never
interchanged. Never write `hashBefore` where a case pins `hashAfter` or the reverse,
nor `stateBefore` where a case pins `stateAfter` or the reverse, nor `moduleState`
where a case pins `eventHead` or the reverse, nor `promptBlob` where a case pins
`blockIndex`, nor `generatedTree` where a case pins `attribution`. The
genesis-parent placeholder `ZERO64` is the digit `0` sixty-four times and is never
confused with the absent-hash `None` of a creation step. The verdict tokens are
exactly `clean` and `anomalies`; never write `ok` or `dirty` in their place. The
report's fixed header token is exactly `napl migrate audit v1`; never abbreviate or
reword it, and never drop the trailing newline that ends the report.

Every case above is realized by exactly one dedicated verbatim test; a narrower,
neighboring, or recomputed test does not discharge a case; any supplemental
table-driven or integration test is separately named and never substitutes for a
dedicated test; and the count of dedicated tests is at least the count of frontmatter
cases.

Comment rules: no line or block comments anywhere in the generated code; no doc
comment on a private item; a module `//!` summary and `///` on public items only; no
doctest code blocks in any doc comment; no em dashes in any string, comment, or doc
this module emits. Every struct that deserializes external JSON does so only through
the fields this module reads and never fabricates a value the input did not carry.
