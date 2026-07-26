# Store transaction core: markers, locks, recovery, and install planning as a pure decision core

This module is the pure decision core of the NAPL store's transaction protocol. It
owns every marker and lock record type and every policy decision the on-disk shell
needs, and it does all of this without touching a filesystem, a clock, or a source
of randomness. The shell (`store_io`) performs the syscalls and observes facts;
this module turns those facts into decisions and owns the exact bytes of the records
the shell writes. It is total, deterministic, and pure relative to its inputs, so
every rule below is a conformance-pinned function, not a described intention. It
covers four areas:

- **The record types**: the commit marker, the attempt marker, the lock file, and
  the ordered install step, each with a canonical serialization the shell writes
  byte for byte and a strict parse the shell reads back.
- **The recovery decision table**: classifying a commit marker against HEAD, and
  converting a durable attempt marker into an interrupted event exactly once.
- **The complete lock lifecycle as a decision core**: exclusive-creation acquisition,
  parsing a lock file (with malformed treatment), token-checked release, same-host
  liveness, and rename-aside steal serialized under the janitor lock.
- **Install-step planning and path classification**: turning a generated-tree diff
  into the complete ordered, stamp-last install plan (domain writes, then snapshot-wide
  views, then permission changes, then deletions), and classifying any path into
  exactly one of three authority classes as a total function.

Bring in `serde`, `serde_json`, and use `store_hash` for canonical JSON so the
record bytes match every other object kind's canonical form.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned
by the toolchain, leave it alone. Create this module as its own member crate in a
subdirectory named `store_txn_core/`: `store_txn_core/Cargo.toml` (package name
`store_txn_core`) and `store_txn_core/src/lib.rs`. Touch nothing outside
`store_txn_core/`. Ensure `cargo test` passes from the workspace root before
finishing.

## Builds on two modules of this workspace

This crate composes on two generated sibling crates. Use each one's public API, do
not reimplement its types or logic, and do not depend on any hand-written crate.
Depend on exactly these two, and do not bring in the `sha2` crate directly.

- **`store_hash`** (`../store_hash`) supplies the canonical JSON encoding. It uses
  `store_hash::canonical_json(value: &serde_json::Value) -> Vec<u8>` to serialize
  every record type: a record's canonical bytes are the canonical JSON of its
  serialized value, sorted keys, compact, one trailing newline. This module never
  reimplements canonical JSON.
- **`store_tree`** (`../store_tree`) supplies the generated-tree diff this module
  plans installs from. It uses `store_tree::TreeChange` with its three variants
  `TreeChange::Added { path: String, hash: String, mode: u32 }`, `TreeChange::Removed
  { path: String, hash: String, mode: u32 }`, and `TreeChange::Modified { path:
  String, old_hash: String, old_mode: u32, new_hash: String, new_mode: u32 }`. This
  module consumes a slice of tree changes and never reimplements tree diffing.

This module performs no I/O of any kind. It never opens a file, never reads a clock,
never draws a random token, and never probes a live process; the shell hands it the
host, the token, the process-liveness boolean, and the ancestry boolean, and this
module decides.

## The record types

### The lock file

Expose a public struct `LockFile` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`,
`serde::Serialize`, `serde::Deserialize`, with `deny_unknown_fields`) with exactly
these public fields, serialized under exactly these wire names: `host: String`,
`pid: u64`, `purpose: String`, `start_time: u64` (wire name `startTime`), and
`token: String`. Its canonical bytes are the canonical JSON of the serialized value.

### The attempt marker

Expose a public struct `AttemptMarker` (same derives, `deny_unknown_fields`) with
exactly these public fields under these wire names: `attempt_id: String` (wire name
`attemptId`), `diagnostics: Vec<String>` (a list of diagnostic blob hashes, possibly
empty), `module: String`, `operation: String`, `state: AttemptState`, and `target:
Option<String>` serialized only when present (the target key is omitted entirely when
`None`). Expose a public enum `AttemptState` (same derives, serialized as a string)
with exactly the variants `InFlight` (wire token `inFlight`) and `Completed` (wire
token `completed`); an unknown state token is rejected.

### The commit marker and install step

Expose a public struct `CommitMarker` (same derives, `deny_unknown_fields`) with
exactly these public fields under these wire names: `domain: String` (the module
whose domain this transaction owns), `owner: String` (the owner token), `snapshot:
String` (the snapshot hash this marker is keyed by), and `steps: Vec<InstallStep>`
(the ordered install steps).

Expose a public enum `InstallStep` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`)
internally tagged by a field named `op`, with exactly these four variants and wire
tokens: `WriteFile { path: String, hash: String, mode: u32 }` (wire token
`writeFile`), `WriteView { path: String, hash: String }` (wire token `writeView`, a
snapshot-wide derived view with no mode), `SetMode { path: String, mode: u32 }` (wire
token `setMode`), and `DeleteFile { path: String }` (wire token `deleteFile`).
Because serde does not enforce `deny_unknown_fields` through an internally tagged
enum, hand-write a strict `Deserialize` for `InstallStep` that reads the `op` tag,
accepts exactly the fields that variant defines and no others (an unknown sibling key
is rejected), and rejects any `op` token outside the four above. Serialize each
variant as a single JSON object carrying its `op` token and exactly its own fields;
its canonical bytes sort the keys, so a `writeFile` serializes its keys in the order
`hash`, `mode`, `op`, `path`.

## The recovery decision table

### Classifying a commit marker

Expose `classify_marker(is_ancestor_or_equal: bool, owner_live: bool) ->
MarkerDisposition`, a total function of exactly two booleans. When the marker's
snapshot is HEAD or an ancestor of HEAD the commit succeeded, so the disposition is
`RollForwardDelete` regardless of whether the owner is live: run the installer to
current HEAD, then delete the marker. When the marker's snapshot is not an ancestor,
a live owner means the running writer is inside its deliberate pre-HEAD window, so
the disposition is `LeavePreHeadWindow`; a dead owner means the commit never landed,
so the disposition is `DeleteAndCollect`: delete the marker and let the janitor
collect its objects. Expose a public enum `MarkerDisposition` (deriving `Debug`,
`Clone`, `PartialEq`, `Eq`) with exactly the variants `RollForwardDelete`,
`LeavePreHeadWindow`, and `DeleteAndCollect`.

### Converting an attempt marker to an event

Expose `attempt_disposition(state: AttemptState, event_exists: bool) ->
AttemptOutcome`, a total function. An in-flight attempt with no event carrying its
attempt id yet yields `EmitInterrupted`: recovery records a `gen` or `derivation`
event with outcome interrupted. An in-flight attempt whose attempt id already names
an event yields `SkipDuplicate`: a crash between the event commit and the marker
delete must never fabricate a duplicate. A completed attempt yields
`NoEventCompleted` whether or not an event exists, because a completed record names a
finished operation and never fabricates an interruption. Expose a public enum
`AttemptOutcome` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`) with exactly the
variants `EmitInterrupted`, `SkipDuplicate`, and `NoEventCompleted`.

## The lock lifecycle

### Exclusive-creation acquisition

Acquisition is the first rule of the lock lifecycle: a lock is taken by an exclusive
atomic creation of its lock file (the shell's `O_CREAT|O_EXCL`), so exactly one caller
can win a vacant lock and every other caller instead observes a lock file that already
exists. Expose `acquire_decision(observed: AcquireObservation) -> AcquireDecision`, a
total function of the pre-create observation the shell hands it, deciding nothing from
a filesystem and only from the injected observation. Expose a public enum
`AcquireObservation` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`) with exactly these
variants: `Absent` (no lock file exists, so the exclusive create succeeds), `HeldLive`
(a lock file exists, parses, and its owner is live on this host), `HeldForeignHost` (a
lock file exists, parses, and its owner is on a foreign host, which is never judged
dead here), `HeldDead` (a lock file exists, parses, and its owner is dead on this
host), and `HeldMalformed` (a lock file exists but fails to parse, so it is held-and-
stale-eligible and never trusted). Expose a public enum `AcquireDecision` (deriving
`Debug`, `Clone`, `PartialEq`, `Eq`) with exactly the variants `Acquired`,
`AlreadyHeld`, and `ContendStaleEligible`.

The decision is total: `Absent` yields `Acquired`, the exclusive create won a vacant
lock and the caller now holds it; `HeldLive` and `HeldForeignHost` each yield
`AlreadyHeld`, a lock a live or foreign-host owner holds is never acquired and never
stolen; `HeldDead` and `HeldMalformed` each yield `ContendStaleEligible`, the existing
lock is stale-eligible so the caller enters the rename-aside steal protocol under the
janitor lock (deciding the steal itself through `steal_decision`) rather than acquiring
directly. Losing the exclusive create to a live owner is exactly the `HeldLive`
observation yielding `AlreadyHeld`; winning a vacant lock is exactly the `Absent`
observation yielding `Acquired`.

### Parsing a lock file

Expose `parse_lock(bytes: &[u8]) -> LockState`. It attempts to parse the bytes as a
`LockFile`; on success it returns `LockState::Parsed(LockFile)`, and on any failure
(not valid JSON, missing a required field, or carrying an unknown field under
`deny_unknown_fields`) it returns `LockState::MalformedStaleEligible`. A lock file
that fails to parse is treated as held-and-stale-eligible and is never trusted: it is
never parsed into partial fields and never treated as releasable by token. Expose a
public enum `LockState` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`) with exactly
the variants `Parsed(LockFile)` and `MalformedStaleEligible`.

### Token-checked release

Expose `release_decision(held_token: &str, release_token: &str) -> ReleaseDecision`.
Release is allowed only when the release token equals the held token, yielding
`Released`; any other token yields `Denied`. Expose a public enum `ReleaseDecision`
(deriving `Debug`, `Clone`, `PartialEq`, `Eq`) with exactly the variants `Released`
and `Denied`.

### Liveness

Expose `liveness_decision(lock_host: &str, observer_host: &str, probe_alive: bool) ->
Liveness`. Liveness is judged only on the same host: when the lock's host differs
from the observer's host the result is `ForeignHost` regardless of the probe, because
a process on another machine can never be judged dead here and is therefore never
stealable. On the same host the result is `Live` when the process probe reports the
owner alive and `Dead` when it reports the owner gone. Expose a public enum
`Liveness` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`) with exactly the variants
`Live`, `Dead`, and `ForeignHost`.

### Rename-aside steal, serialized under the janitor lock

Expose `steal_decision(liveness: Liveness, janitor_held: bool) -> StealDecision`.
Only a `Dead` owner is ever stealable, and only under the janitor lock, so that two
recoverers cannot race: a `Dead` owner with the janitor lock held yields `Steal`
(atomically rename the lock aside), a `Dead` owner without the janitor lock held
yields `NeedJanitorLock` (acquire the janitor lock first), and a `Live` or
`ForeignHost` owner yields `Refuse` regardless of the janitor lock. Expose a public
enum `StealDecision` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`) with exactly the
variants `Steal`, `Refuse`, and `NeedJanitorLock`.

## Install-step planning

Expose `plan_install_steps(diff: &[store_tree::TreeChange]) -> Vec<InstallStep>`. It
turns a generated-tree diff into the complete ordered install plan the shell installs
without reordering, so a shell can never misorder a materialization. The order is the
design's durability order: every domain-owned write first, then every snapshot-wide
derived view, then every permission change, then every deletion, and within each of
those four groups the steps are sorted by path. This is stamp-last by construction:
the durable installed stamp is not an install step and is never part of the plan this
core returns; the installer writes that stamp after every step of this plan is durable,
so the stamp never certifies non-durable contents. The planner never emits a stamp step.

The planner routes each tree change by classifying its path with `classify_path` and by
whether the change is a content write, a mode-only change, or a removal:

- An added path, or a modified path whose content hash changed, that classifies as
  `DomainOwned` becomes a `WriteFile` step carrying the path, the new hash, and the new
  mode.
- An added path, or a modified path whose content hash changed, that classifies as
  `SnapshotWideDerived` becomes a `WriteView` step carrying the path and the new hash
  and no mode.
- A modified path whose content hash is unchanged but whose mode changed, classifying
  as `DomainOwned`, becomes a `SetMode` step carrying the path and the new mode; a
  snapshot-wide derived view carries no mode, so a view's mode-only change contributes
  no step.
- A removed path that is not build-local ephemera becomes a `DeleteFile` step carrying
  the path.
- A path that classifies as `BuildLocalEphemera` is never authoritative and never
  installed, so it contributes no step whether it was added, modified, or removed.

Each tree change therefore yields exactly one step or none, and no change yields two.
The returned vector lists all `WriteFile` steps first sorted by path, then all
`WriteView` steps sorted by path, then all `SetMode` steps sorted by path, then all
`DeleteFile` steps sorted by path, so domain content is durable before its snapshot-wide
views, views before permission changes, and every write durable before any obsolete
entry is removed. An empty diff yields an empty plan.

## Path classification

Expose `classify_path(path: &str) -> PathClass`, a total function that maps every
path into exactly one of three authority classes. Build-local ephemera is recognized
first: a path under a `target/` directory, or a `Cargo.lock`, or anything under
`tmp/`, is `BuildLocalEphemera`. Then the snapshot-wide derived views: the `map.json`
cache and the workspace root manifest `Cargo.toml` are `SnapshotWideDerived`. Every
other path, a module's crate file or a per-module derivation document, is
`DomainOwned`. This precedence makes the function total: every input string maps to
exactly one class and no input is unclassified. Expose a public enum `PathClass`
(deriving `Debug`, `Clone`, `PartialEq`, `Eq`) with exactly the variants
`DomainOwned`, `SnapshotWideDerived`, and `BuildLocalEphemera`.

## The error type

Expose a public enum `TxnCoreError` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`)
with exactly the variant `Malformed(String)`, carrying a human-readable context
string, returned by the strict parse of a record whose JSON carries an unknown field
or an unknown wire token. The strict record parses are exposed as three public
functions, `parse_commit_marker(bytes: &[u8]) -> Result<CommitMarker, TxnCoreError>`,
`parse_attempt_marker(bytes: &[u8]) -> Result<AttemptMarker, TxnCoreError>`, and
`parse_install_step(bytes: &[u8]) -> Result<InstallStep, TxnCoreError>`, each yielding
`Malformed` on a record whose JSON carries an unknown field or an unknown wire token.
Parsing that reaches the lock lifecycle instead of a record constructor uses
`parse_lock`, which never errors and returns `MalformedStaleEligible`.

## Canonical record bytes

The serialization counterpart of the strict parses is exposed as three public
functions that each return one record type's canonical bytes:
`canonical_commit_marker(m: &CommitMarker) -> Vec<u8>`, `canonical_attempt_marker(m:
&AttemptMarker) -> Vec<u8>`, and `canonical_lock(l: &LockFile) -> Vec<u8>`. Each
returns the canonical JSON of the record's serialized value through
`store_hash::canonical_json`, sorted keys, compact, one trailing newline, so its
output is byte for byte the value the matching `parse_commit_marker`,
`parse_attempt_marker`, or `parse_lock` accepts back and byte for byte the canonical
literal this prompt's fixtures pin for that record. These functions never reimplement
canonical JSON and never spell the bytes by hand; they serialize the record and defer
to `store_hash::canonical_json`, keeping this module the sole authority over the
canonical form.

These three functions are the only sanctioned way for any consumer to obtain a
record's bytes: every consumer, `store_io` and `migrate_io` included, calls
`canonical_commit_marker`, `canonical_attempt_marker`, or `canonical_lock` and never
privately re-derives the bytes of a commit marker, an attempt marker, or a lock file.
Canonical byte authority stays in this module, and the shell writes exactly what these
functions return.

## Fixtures the tests pin

These fixtures are referenced by name in the test suite. The sixty-four-character
hash constants are each a single repeated hex digit: `SNAP` is sixty-four `1`,
`FILEHASH` sixty-four `2`, `DIAG` sixty-four `3`, `VIEWHASH` sixty-four `4`,
`NEWHASH` sixty-four `5`, and `OLDHASH` sixty-four `6`, all well-formed lowercase-hex
tokens compared only for equality. Every canonical byte string below is the exact value the reference
computation `store-txn-ref.py` pins.

Record fixtures:

- **LOCK**: the `LockFile` with host `host-a`, pid `4321`, purpose `domain:greeting`,
  start time `1000`, token `tok-aaaa`. Its canonical bytes are exactly
  `{"host":"host-a","pid":4321,"purpose":"domain:greeting","startTime":1000,"token":"tok-aaaa"}`
  followed by one newline.
- **ATT_INFLIGHT**: the `AttemptMarker` with attempt id `att-0001`, empty
  diagnostics, module `greeting`, operation `agent-run`, state `InFlight`, target
  `rust`. Its canonical bytes are exactly
  `{"attemptId":"att-0001","diagnostics":[],"module":"greeting","operation":"agent-run","state":"inFlight","target":"rust"}`
  followed by one newline.
- **ATT_DONE**: the `AttemptMarker` with attempt id `att-0001`, diagnostics holding
  the single hash `DIAG`, module `greeting`, operation `agent-run`, state
  `Completed`, target `rust`. Its canonical bytes are exactly
  `{"attemptId":"att-0001","diagnostics":["3333333333333333333333333333333333333333333333333333333333333333"],"module":"greeting","operation":"agent-run","state":"completed","target":"rust"}`
  followed by one newline.
- **ATT_NOTARGET**: the `AttemptMarker` with attempt id `att-0002`, empty
  diagnostics, module `greeting`, operation `derivation:mapl`, state `InFlight`, and
  no target. Its canonical bytes are exactly
  `{"attemptId":"att-0002","diagnostics":[],"module":"greeting","operation":"derivation:mapl","state":"inFlight"}`
  followed by one newline; the `target` key is omitted entirely.
- **COMMIT**: the `CommitMarker` with domain `greeting`, owner `tok-aaaa`, snapshot
  `SNAP`, and one step, a `WriteFile` of path `greeting/src/lib.rs`, hash `FILEHASH`,
  mode `33188`. Its canonical bytes are exactly
  `{"domain":"greeting","owner":"tok-aaaa","snapshot":"1111111111111111111111111111111111111111111111111111111111111111","steps":[{"hash":"2222222222222222222222222222222222222222222222222222222222222222","mode":33188,"op":"writeFile","path":"greeting/src/lib.rs"}]}`
  followed by one newline.
- **STEP_WRITE**: the `WriteFile` step of path `greeting/src/lib.rs`, hash
  `FILEHASH`, mode `33188`. Its canonical bytes are exactly
  `{"hash":"2222222222222222222222222222222222222222222222222222222222222222","mode":33188,"op":"writeFile","path":"greeting/src/lib.rs"}`
  followed by one newline.
- **STEP_VIEW**: the `WriteView` step of path `map.json`, hash `VIEWHASH`. Its
  canonical bytes are exactly
  `{"hash":"4444444444444444444444444444444444444444444444444444444444444444","op":"writeView","path":"map.json"}`
  followed by one newline.
- **STEP_SETMODE**: the `SetMode` step of path `greeting/src/lib.rs`, mode `33261`.
  Its canonical bytes are exactly
  `{"mode":33261,"op":"setMode","path":"greeting/src/lib.rs"}` followed by one
  newline.
- **STEP_DELETE**: the `DeleteFile` step of path `greeting/src/old.rs`. Its canonical
  bytes are exactly `{"op":"deleteFile","path":"greeting/src/old.rs"}` followed by one
  newline.
- **LOCK_GARBAGE**: the byte string `not a lock at all`, which is not valid JSON.
  `parse_lock` returns `MalformedStaleEligible`.
- **LOCK_EXTRA**: the LOCK canonical JSON with an extra top-level key `"bogus": 1`
  added. Under `deny_unknown_fields` it fails to parse, so `parse_lock` returns
  `MalformedStaleEligible`.

Planning fixtures:

- **PLAN_MIXED**: a tree diff of three changes in this input order: a
  `TreeChange::Modified` of path `greeting/src/lib.rs` from old hash `OLDHASH` and old
  mode `33188` to new hash `FILEHASH` and new mode `33188` (a content change, since the
  hash differs), a `TreeChange::Removed` of path `greeting/src/old.rs`, and a
  `TreeChange::Added` of path `greeting/src/new.rs` with hash `NEWHASH` and mode
  `33188`. All three paths are domain-owned. `plan_install_steps` returns exactly, in
  this order, a `WriteFile` of `greeting/src/lib.rs` (hash `FILEHASH`, mode `33188`), a
  `WriteFile` of `greeting/src/new.rs` (hash `NEWHASH`, mode `33188`), and a
  `DeleteFile` of `greeting/src/old.rs`: both writes first sorted by path, then the
  delete.
- **PLAN_EMPTY**: an empty tree diff. `plan_install_steps` returns an empty vector.
- **PLAN_FULL**: a tree diff exercising all four install-step kinds and the ephemera
  skip, given in this deliberately unsorted input order: a `TreeChange::Removed` of
  path `target/debug/junk.o`, a `TreeChange::Modified` of path `map.json` from old hash
  `OLDHASH` and old mode `33188` to new hash `VIEWHASH` and new mode `33188`, a
  `TreeChange::Removed` of path `greeting/src/old.rs`, a `TreeChange::Added` of path
  `greeting/src/new.rs` with hash `NEWHASH` and mode `33188`, a `TreeChange::Modified`
  of path `greeting/src/perm.rs` from old hash `FILEHASH` and old mode `33188` to new
  hash `FILEHASH` and new mode `33261` (a mode-only change, the hash unchanged on both
  sides), a `TreeChange::Modified` of path `greeting/src/lib.rs` from old hash `OLDHASH`
  and old mode `33188` to new hash `FILEHASH` and new mode `33188`, a
  `TreeChange::Modified` of path `Cargo.toml` from old hash `OLDHASH` and old mode
  `33188` to new hash `VIEWHASH` and new mode `33188`, and a `TreeChange::Removed` of
  path `greeting/src/gone.rs`. `plan_install_steps` returns exactly, in this order: a
  `WriteFile` of `greeting/src/lib.rs` (hash `FILEHASH`, mode `33188`), a `WriteFile` of
  `greeting/src/new.rs` (hash `NEWHASH`, mode `33188`), a `WriteView` of `Cargo.toml`
  (hash `VIEWHASH`), a `WriteView` of `map.json` (hash `VIEWHASH`), a `SetMode` of
  `greeting/src/perm.rs` (mode `33261`), a `DeleteFile` of `greeting/src/gone.rs`, and a
  `DeleteFile` of `greeting/src/old.rs`. The `target/debug/junk.o` change contributes no
  step because build-local ephemera is never installed. This proves the four groups
  appear in the order writes, then views, then permissions, then deletions, and that
  each group is sorted by path (`greeting/src/lib.rs` before `greeting/src/new.rs`,
  `Cargo.toml` before `map.json`, `greeting/src/gone.rs` before `greeting/src/old.rs`).

## Test and code discipline

The frontmatter test suite is a contract, not a sketch. Each case in it is realized
by its own dedicated test function that exercises only that case, so the number of
dedicated tests is at least the number of frontmatter cases. Never fold two or more
cases into one shared test, and a single test that loops over a table of inputs never
counts as the dedicated test any of those inputs requires: such a combined test may
exist only as an extra. Cases that differ only in their input while sharing an
expected shape are still distinct cases, each owed its own dedicated test.

Enumerate the case families by name, each owed its own dedicated verbatim test. The
canonical-bytes cases: the LOCK case, the ATT_INFLIGHT case, the ATT_DONE case, the
ATT_NOTARGET case, the COMMIT case, the STEP_WRITE case, the STEP_VIEW case, the
STEP_SETMODE case, and the STEP_DELETE case, each its own test asserting the full
canonical byte string. The round-trip cases: the LOCK round-trip, the ATT_INFLIGHT
round-trip, and the COMMIT round-trip, each its own test. The marker classification
cases: the two ancestor cases (live owner and dead owner, both `RollForwardDelete`,
proving the owner-liveness is irrelevant when ancestor), the non-ancestor live case
(`LeavePreHeadWindow`), and the non-ancestor dead case (`DeleteAndCollect`), each its
own test. The attempt-disposition cases: in-flight without event
(`EmitInterrupted`), in-flight with event (`SkipDuplicate`), completed without event
(`NoEventCompleted`), and completed with event (`NoEventCompleted`), each its own
test. The lock-parse cases: the well-formed LOCK (`Parsed`), the garbage LOCK_GARBAGE
(`MalformedStaleEligible`), and the extra-key LOCK_EXTRA (`MalformedStaleEligible`),
each its own test. The release cases: matching token (`Released`) and differing token
(`Denied`). The liveness cases: same-host live (`Live`), same-host dead (`Dead`),
foreign-host with a live probe (`ForeignHost`), and foreign-host with a dead probe
(`ForeignHost`), each its own test, the last two proving the host gate overrides the
probe. The steal cases: dead with the janitor lock (`Steal`), dead without it
(`NeedJanitorLock`), live with the janitor lock (`Refuse`), and foreign-host with the
janitor lock (`Refuse`), each its own test. The acquisition cases: exclusive-create
over no existing lock (`observed` `Absent`, `Acquired`), create losing the race to a
live owner (`observed` `HeldLive`, `AlreadyHeld`), contending a foreign-host owner
(`observed` `HeldForeignHost`, `AlreadyHeld`), contending a dead same-host owner
(`observed` `HeldDead`, `ContendStaleEligible`), and contending a malformed lock
(`observed` `HeldMalformed`, `ContendStaleEligible`), each its own test, the two
`AlreadyHeld` cases and the two `ContendStaleEligible` cases proving the input variant
they name and never discharging their sibling. The path-classification cases, each named
by the exact frontmatter given: path it hands `classify_path` and each its own test:
the crate file `greeting/src/lib.rs` (`DomainOwned`), the derivation document
`derivations/greeting/mapl.yaml` (`DomainOwned`), the map cache `map.json`
(`SnapshotWideDerived`), the workspace manifest `Cargo.toml` (`SnapshotWideDerived`),
the target entry `target/debug/build` (`BuildLocalEphemera`), the staging lockfile
`Cargo.lock` (`BuildLocalEphemera`), and the unmatched-path totality case
`greeting/notes.txt` (`DomainOwned`). Each path case's dedicated test passes
`classify_path` that case's own frontmatter given: path byte for byte and asserts its
pinned class; a path of the same class but a different string is a neighboring
stand-in that does not discharge the case, so the derivation-document case is tested
with `derivations/greeting/mapl.yaml` and no other domain-owned path, the target-entry
case with `target/debug/build` and no other ephemeral path, and the unmatched-path
totality case with `greeting/notes.txt` and no other unclassified path. The install-planning
cases: PLAN_MIXED (the ordered write-write-delete plan), PLAN_EMPTY (the empty plan),
and PLAN_FULL (the full ordered plan across all four step kinds with the ephemera
skip), each its own test. The rejection cases: the commit-marker unknown top-level field, the
install-step unknown field, the attempt-marker unknown field, the install-step
unknown op token, and the attempt-marker unknown state token, each its own test.

Inside a case's dedicated test, hand the code exactly the fixture or the argument
tuple that case names, byte for byte, and assert its pinned expectation verbatim: no
shorter or more convenient stand-in, no re-derivation of a value the case pins as a
literal, and no weakening of a pinned equality into an inequality-only or recomputed
check. Every canonical-bytes case serializes the named record with
`store_hash::canonical_json` over its serialized value and compares the result to the
full literal byte string given above, never a prefix and never a re-spelling: the
ATT_NOTARGET case asserts the `target` key is absent by comparing to its exact
literal, the STEP_VIEW case asserts no `mode` key by comparing to its exact literal,
and the COMMIT case asserts the nested step's keys are sorted `hash`, `mode`, `op`,
`path` by comparing to its exact literal. Each round-trip case serializes its named
record to canonical bytes, parses those bytes back through the record's strict
`Deserialize`, and asserts the recovered value equals the original verbatim, never
weakening that equality into a mere `is_ok` acceptance.

The decision-table cases pass exactly the argument tuple the case names and assert
the exact returned variant, never a neighboring variant and never a mere
discriminant check. The named-substitution prohibitions for this module's confusable
tokens are strict: never return `RollForwardDelete` where a case pins
`DeleteAndCollect` or `LeavePreHeadWindow`; never `EmitInterrupted` where a case pins
`SkipDuplicate` or `NoEventCompleted`; never `Live` where a case pins `Dead` or
`ForeignHost`; never `Steal` where a case pins `Refuse` or `NeedJanitorLock`; never
`Released` where a case pins `Denied`; never `DomainOwned` where a case pins
`SnapshotWideDerived` or `BuildLocalEphemera`; never `Parsed` where a case pins
`MalformedStaleEligible`; never `Acquired` where a case pins `AlreadyHeld` or
`ContendStaleEligible`; never `AlreadyHeld` where a case pins `Acquired` or
`ContendStaleEligible`; and never the wire token `inFlight` where a case pins
`completed`, `writeFile` where a case pins `writeView`, `setMode`, or `deleteFile`,
`startTime` where a case pins another field, or `attemptId` where a case pins
`operation`. Each confusable token is transcribed exactly as its case names it. The
two ancestor cases differ only in `owner_live` and each is its own test; the two
foreign-host cases differ only in `probe_alive` and each is its own test; the two
completed attempt cases differ only in `event_exists` and each is its own test; none
of these pairs discharges its sibling.

The rejection cases construct exactly the malformed JSON the case describes, built by
taking the named fixture's canonical JSON and applying only the one described
mutation using that mutation's exact literal tokens, and assert `TxnCoreError::
Malformed`. Every extra-key case inserts the key named `bogus` with the integer value
`1`, exactly `"bogus": 1`, never a renamed key such as `extra` and never a restyled
value such as the string `"nope"`, and no extra-key case discharges another: the
commit-marker case starts from COMMIT and adds the key at the object top level, the
install-step case starts from COMMIT and adds it to the single step object, and the
attempt-marker case starts from ATT_INFLIGHT and adds it at the top level. The
unknown-op case starts from STEP_WRITE and sets its `op` to exactly `"frobnicate"`,
and the unknown-state case starts from ATT_INFLIGHT and sets its `state` to exactly
`"bogus"`; each asserts `TxnCoreError::Malformed` and neither is a mere `is_err`
check. The install-step unknown-field and unknown-op cases both prove the hand-written
strict `Deserialize` of the internally tagged `InstallStep`, which serde would
otherwise let pass.

The install-planning cases assert the returned vector equals the pinned step list
exactly, element for element in the pinned order, never weakening the equality into a
length-only or membership check and never reordering: PLAN_MIXED asserts the exact
three-step vector `WriteFile greeting/src/lib.rs`, `WriteFile greeting/src/new.rs`,
`DeleteFile greeting/src/old.rs` in that order, proving writes precede deletes and
each group is path-sorted, and PLAN_EMPTY asserts an empty vector. PLAN_FULL asserts
the exact seven-step vector `WriteFile greeting/src/lib.rs`, `WriteFile
greeting/src/new.rs`, `WriteView Cargo.toml`, `WriteView map.json`, `SetMode
greeting/src/perm.rs`, `DeleteFile greeting/src/gone.rs`, `DeleteFile greeting/src/old.rs`
in that order, each step carrying its pinned hash or mode, proving the four groups
appear in the order writes, then views, then permissions, then deletions, that each
group is path-sorted, that a mode-only change becomes a `SetMode` step and a
snapshot-wide change becomes a `WriteView` step, and that the `target/debug/junk.o`
build-local ephemera change is dropped entirely. The classify_path
totality case asserts an unmatched path still returns a class, proving the function
is total over every input string.

Closing mandate on one-to-one case fidelity. Every case in the frontmatter test suite
above, without exception, is realized by exactly one dedicated test that hands the
code that case's own fixture or argument tuple with its literal values copied verbatim
from the case, and asserts that case's own pinned expectation, neither narrower nor
recomputed. A test that inspects a different or narrower property than its case
declares, that swaps in a lighter or neighboring fixture, that weakens a pinned
equality into an `is_ok` or inequality-only check, or that reuses a sibling case's
values, does not discharge the case and leaves it untested. Two cases that share a
shape but differ in an argument or in the property asserted are two separate cases,
each owed its own verbatim test: the four attempt-disposition cases never discharge
one another, the four liveness cases never discharge one another, the four steal cases
never discharge one another, the five acquisition cases never discharge one another,
the seven path cases never discharge one another, the three install-planning cases
never discharge one another, the nine canonical-bytes cases never discharge one
another, and the five rejection cases never discharge one another. Supplemental tests beyond the suite are named for what
they add and are never counted as, nor substituted for, any suite case's dedicated
test. The number of dedicated tests is therefore at least the number of frontmatter
cases, and each case above is discharged by its own verbatim test.

The canonical-record-byte cases are three, one per public canonical byte function,
each owed its own dedicated verbatim test bound by name and none discharged by any
existing canonical-bytes case. The canonical_lock case hands `canonical_lock` the
LOCK fixture record and asserts the returned bytes equal the full LOCK canonical byte
string given above verbatim. The canonical_attempt_marker case hands
`canonical_attempt_marker` the ATT_INFLIGHT fixture record and asserts the returned
bytes equal the full ATT_INFLIGHT canonical byte string verbatim. The
canonical_commit_marker case hands `canonical_commit_marker` the COMMIT fixture record
and asserts the returned bytes equal the full COMMIT canonical byte string verbatim.
Each asserts the exact pinned literal, never a prefix, never a re-spelling, and never a
re-derivation of the pinned bytes, reusing the same literal its named fixture already
pins rather than recomputing a fresh value. Each test may additionally close the round
trip by parsing the returned bytes back through the record's own parse and asserting the
recovered record equals the original, `parse_lock` returning `LockState::Parsed` of the
equal lock and `parse_commit_marker` and `parse_attempt_marker` each returning `Ok` of
the equal record. These three cases never discharge one another, and none is ever
counted as, nor substituted for, any existing canonical-bytes case's dedicated test.

Write no explanatory line or block comments in the generated code, and no doc comment
on any private item. The crate keeps its module-level `//!` summary. Every public
type, every public enum variant, and every public function carries a `///` doc
comment restating its contract; a public struct field carries a `///` doc comment
only where its name alone does not convey the contract, and simply named fields may
carry none. The private helper functions and private constants of this module carry
no doc comment. Beyond the module summary and these public-item doc comments the code
carries no commentary of any kind. Use no em dashes anywhere in the generated code,
including inside string literals and doc comments.
