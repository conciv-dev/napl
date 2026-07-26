# Store I/O: the on-disk object store, publication, HEAD, markers, and recovery

This module is the shell of the NAPL content-addressed store: the layer that turns
the pure object model and the pure transaction decision core into real bytes on a
real filesystem. Everything the store keeps lives under a store root directory,
laid out exactly as the design of record fixes it, and every observable effect of
this module is a deterministic function of the store's contents plus the caller's
arguments. It does the actual syscalls; it never decides policy that the decision
core owns. It has five jobs:

- **The disk object provider**: it implements the reducer's read trait over the
  on-disk layout, so the same typed queries that run against an in-memory provider
  run unchanged against a real store.
- **Object publication**: one no-replace publication primitive that writes an
  object's envelope bytes into the store exactly once, verifying an already-present
  object rather than replacing it.
- **HEAD read and compare-and-set**: reading the current snapshot hash and moving
  HEAD forward only from an expected prior value.
- **Markers**: writing the per-transaction commit marker and the per-writer attempt
  marker as canonical bytes at their keyed paths, and reading them back for
  recovery.
- **Recovery, installation, and the janitor**: the startup recovery pass that
  drives the pure decision core over the markers it finds, the monotonic installer
  that materializes HEAD into the live tree behind a durable stamp, and the janitor
  that collects dead-writer litter.

Bring in `serde_json` for reading marker bytes back into the decision core's types.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned
by the toolchain, leave it alone. Create this module as its own member crate in a
subdirectory named `store_io/`: `store_io/Cargo.toml` (package name `store_io`) and
`store_io/src/lib.rs`. Touch nothing outside `store_io/`. Ensure `cargo test`
passes from the workspace root before finishing.

## Builds on five modules of this workspace

This crate composes on five generated sibling crates. Use each one's public API, do
not reimplement its types or logic, and do not depend on any hand-written crate.
Depend on exactly these five, and do not bring in the `sha2` crate directly.

- **`store_hash`** (`../store_hash`) supplies the envelope framing and the read
  verifier. It uses `store_hash::ObjectKind` (the variants `ObjectKind::Blob` and
  `ObjectKind::Snapshot` among the kinds), `store_hash::envelope_bytes(kind:
  store_hash::ObjectKind, payload: &[u8]) -> Vec<u8>`, `store_hash::object_name(kind:
  store_hash::ObjectKind, payload: &[u8]) -> String`, and
  `store_hash::verify_object(name: &str, bytes: &[u8]) -> Result<...>` to verify an
  already-present object during publication. This module never reimplements the
  envelope format, canonical JSON, or hashing, and never hand-rolls a SHA-256.
- **`store_objects`** (`../store_objects`) supplies the snapshot type whose spine
  this module walks during recovery. It uses `store_objects::Snapshot` with its
  public `parents` and `seq` fields to decide whether a marker's snapshot is an
  ancestor of, or equal to, HEAD, reading each snapshot object through this module's
  own provider. This module walks only the snapshot spine (parents and seq) and
  never deserializes module-state or event bodies to answer an ancestry question.
- **`store_reduce`** (`../store_reduce`) supplies the read trait this module
  implements. It uses `store_reduce::ObjectProvider` with exactly its two methods
  `object_bytes(&self, hash: &str) -> Option<Vec<u8>>` and `head_snapshot_hash(&self)
  -> Option<String>`. This module implements that trait, and only that trait, for a
  disk-backed provider; it never adds a third method to the trait and never widens
  its contract.
- **`store_txn_core`** (`../store_txn_core`) supplies every marker and lock type, the
  canonical byte serialization of each, and every recovery, lock-lifecycle,
  install-planning, and path-classification decision. It uses
  `store_txn_core::CommitMarker`, `store_txn_core::AttemptMarker`,
  `store_txn_core::LockFile`, `store_txn_core::InstallStep`; the canonical byte
  functions `store_txn_core::canonical_commit_marker(marker:
  &store_txn_core::CommitMarker) -> Vec<u8>`,
  `store_txn_core::canonical_attempt_marker(marker: &store_txn_core::AttemptMarker) ->
  Vec<u8>`, and `store_txn_core::canonical_lock(lock: &store_txn_core::LockFile) ->
  Vec<u8>`, which own the on-disk bytes of a marker or lock; and the decision functions
  `store_txn_core::classify_marker`, `store_txn_core::attempt_disposition`,
  `store_txn_core::plan_install_steps`, `store_txn_core::parse_lock`,
  `store_txn_core::acquire_decision`, `store_txn_core::release_decision`,
  `store_txn_core::liveness_decision`, `store_txn_core::steal_decision`, and
  `store_txn_core::classify_path`. This module performs syscalls and hands their
  observed facts to those pure functions; it never reimplements a decision the core
  owns, and never re-derives or inlines a marker or lock serialization the core
  defines: every marker and lock byte string it writes comes from the core's canonical
  byte functions.
- **`store_tree`** (`../store_tree`) supplies the generated-tree diff that the
  installer feeds to `plan_install_steps`. It uses `store_tree::Tree`,
  `store_tree::diff_trees`, and `store_tree::TreeChange`. This module obtains the
  install work list from the tree diff and never reimplements tree diffing.

## The store layout

A store root is a directory holding, exactly as the design fixes it:

- `objects/<first two hex>/<remaining sixty-two hex>`: one plain file per object,
  its bytes the object's full envelope, committed to git. The object's name is the
  hex SHA-256 of those envelope bytes; the two-character prefix is the fan-out
  directory and the remaining sixty-two characters are the file name.
- `HEAD`: a single line, the current snapshot hash followed by one newline. The only
  mutable committed file in the store.
- `INSTALLED`: a single line, the snapshot hash the live tree was last fully
  materialized to, followed by one newline. Gitignored.
- `markers/<snapshot hash>.json`: per-transaction commit markers. Gitignored.
- `attempts/<owner token>.json`: per-writer attempt markers. Gitignored.
- `locks/<name>.lock`: lock files. Gitignored.
- `tmp/`: staging and publication scratch. Gitignored and never traversed as store
  content.

Every path this module derives from a name uses the hash-encoded name only; module
and target names never form a filesystem path, and a name is used verbatim, never
re-cased or re-encoded.

## The disk provider

Expose a public struct `DiskProvider` holding the store root path, constructed by a
public `DiskProvider::open(root: &std::path::Path) -> DiskProvider` that records the
root and performs no I/O. Implement `store_reduce::ObjectProvider` for it:

- `object_bytes(&self, hash: &str)` reads the file at `objects/<hash[..2]>/<hash[2..]>`
  under the root and returns its raw bytes as `Some(Vec<u8>)`, or `None` when that
  file does not exist. The bytes are returned exactly as they sit on disk, never
  re-framed and never verified here; the reducer verifies them.
- `head_snapshot_hash(&self)` reads the `HEAD` file, strips a single trailing
  newline if present, and returns `Some(String)` of the remaining hash, or `None`
  when `HEAD` does not exist. It trims exactly the trailing newline and returns the
  hash without it.

The disk provider's two answers are byte-for-byte identical to an in-memory
provider built from the same objects and HEAD: a fixture that queries both over the
same store must find them equal on every name and on the head.

## Object publication

Expose a public function `publish_object(root: &std::path::Path, kind:
store_hash::ObjectKind, payload: &[u8], owner_token: &str) -> Result<String,
StoreIoError>`. It publishes an object exactly once and returns the object's name.
The owner token names the unique temp file, so publication is deterministic under a
caller-supplied token and never invents randomness of its own. The protocol, in
order:

1. Frame the envelope with `store_hash::envelope_bytes` and compute the name with
   `store_hash::object_name`.
2. Write the envelope bytes to a uniquely named file under `tmp/` (named by the
   owner token), fsync the file.
3. Ensure the fan-out directory `objects/<name[..2]>/` exists.
4. No-replace link the temp file into `objects/<name[..2]>/<name[2..]>` using a link
   that fails rather than replaces when the target already exists. On success, fsync
   the fan-out directory and unlink the temp file, then return the name.
5. On the already-exists condition, read the existing object's bytes and verify them
   against the expected name with `store_hash::verify_object`: when they match, the
   object was already published, so unlink the temp file and return the name (an
   idempotent success that leaves the existing object untouched); when they do not
   match, return a loud `StoreIoError::Integrity` naming the object, and never
   replace the existing bytes.

A crash anywhere in this protocol leaves only verified-or-invisible objects: the
store never holds a partially written or unverified object under a real name.

## HEAD read and compare-and-set

Expose `read_head(root: &std::path::Path) -> Result<Option<String>, StoreIoError>`
returning the current snapshot hash (trailing newline trimmed) or `None` when HEAD
is absent, and `write_head(root: &std::path::Path, snapshot: &str) -> Result<(),
StoreIoError>` writing the snapshot hash plus one trailing newline through a temp
file and an atomic rename over `HEAD`.

The compare-and-set is the HEAD critical section, and it is a real mutual-exclusion
region, not a bare read-then-write. The critical section is the lock named `HEAD`,
whose file is `locks/HEAD.lock`, taken through the exclusive-creation lock primitive
of the "Locks and stealing" section below. The entire read-compare-write runs while
that lock is held: acquire `locks/HEAD.lock`, re-read HEAD under the lock, compare,
write `next` only on a match, and release the lock before returning on every path,
success or conflict. Two writers can therefore never both observe the expected value
and both win; the second to enter the critical section re-reads the HEAD the first
one wrote and conflicts.

Expose `compare_and_set_head(root: &std::path::Path, expected: Option<&str>, next:
&str) -> Result<(), StoreIoError>`. Holding `locks/HEAD.lock` it re-reads HEAD, and
only when the current value equals `expected` (both `None` for a first-ever HEAD, or
both the same hash) does it write `next`; when the current value differs it returns a
loud `StoreIoError::HeadConflict` carrying the expected and the found values and
leaves `HEAD` exactly as it was. The normative durability order for a HEAD move is
exactly: write the temp file, fsync the temp file, rename over HEAD, fsync the store
directory; a compare-and-set that conflicts performs no write at all. The lock is
released before the function returns whether it wrote, conflicted, or failed.

Expose also `compare_and_set_head_observed(root: &std::path::Path, expected:
Option<&str>, next: &str, on_locked: &mut dyn FnMut(&std::path::Path)) -> Result<(),
StoreIoError>`, which is `compare_and_set_head` with one added seam: once the HEAD
lock is held and before it is released, it calls `on_locked` exactly once with the
store root, on both the success and the conflict paths, so a caller can observe that
the critical section is genuinely held across the read-compare-write. Both functions
share one implementation and one lock discipline, and `compare_and_set_head` is
`compare_and_set_head_observed` with a callback that does nothing.

## Locks and stealing

All locks share one primitive: a lock named `<name>` is the file `locks/<name>.lock`,
taken by exclusive atomic creation that fails rather than replaces when the file
already exists, its bytes the core's canonical lock serialization of a
`store_txn_core::LockFile` (owner token, pid, process start time, host, and purpose).
Lock keys are hash-encoded or fixed literals; a module or target name never forms a
lock path. The named locks this module takes are `HEAD` (the commit critical section),
`install` (live-tree materialization and recovery), and `janitor` (litter collection
and the sole authority under which a steal happens); a domain lock is named by its
module.

Expose `acquire_lock(root: &std::path::Path, name: &str, this_host: &str, is_alive:
&dyn Fn(u64) -> bool) -> Result<LockGuard, StoreIoError>` and `release_lock(guard:
LockGuard) -> Result<(), StoreIoError>`, where a `LockGuard` is a held-lock handle
carrying the lock name and owner token; releasing it checks ownership through
`store_txn_core::release_decision` and removes `locks/<name>.lock`. Acquisition tries
the exclusive create; on success the lock is held. When the file already exists, the
holder's liveness is judged, never assumed: read the existing bytes, parse them with
`store_txn_core::parse_lock`, and, for a parsed lock, apply
`store_txn_core::liveness_decision` with the lock's host, `this_host`, and the result
of the injected `is_alive` probe over the lock's pid; a lock that fails to parse is
held-and-stale-eligible per the core, and a lock on a foreign host is never judged
dead. The liveness of a lock is exactly what these pure functions and the injected
probe say: this module never reads a wall clock and never shells out to a process tool
to decide it.

Feed the liveness verdict to `store_txn_core::steal_decision`. A live or foreign
holder is refused: the lock is left exactly as it was and acquisition fails with
`StoreIoError::Io`. A dead-local or malformed holder is stealable, but a steal is
never a bare delete-then-create and never happens outside the janitor lock. To steal:
acquire the `janitor` lock first; under it, re-read, re-parse, and re-judge the stale
lock so a holder that revived is not stolen; then atomically rename `locks/<name>.lock`
aside to `locks/<name>.lock.stolen`, a rename and never an unlink of the live path,
and exclusively create the fresh `locks/<name>.lock`; then release the janitor lock.
The module never tells `steal_decision` the janitor lock is held unless it holds it.
When the janitor lock itself cannot be taken, the module does not steal: it leaves the
stale lock in place and fails with `StoreIoError::Io`, so two recoverers can never race
a steal.

## Markers

Commit and attempt markers are written as the decision core's canonical bytes,
produced only by `store_txn_core::canonical_commit_marker` and
`store_txn_core::canonical_attempt_marker`, never re-derived here, at their keyed
paths, and read back into the core's types for recovery.

- `write_commit_marker(root: &std::path::Path, marker: &store_txn_core::CommitMarker)
  -> Result<(), StoreIoError>` publishes the commit marker's canonical bytes at
  `markers/<marker.snapshot>.json`. A commit marker is immutable, so publication is
  no-replace, exactly like an object: write the canonical bytes to a temp file under
  `tmp/`, fsync it, then link or create the marker file with a primitive that fails
  rather than replaces when the file already exists, and on success fsync the marker
  directory. On the already-exists condition, read the existing marker's bytes and
  compare them to this marker's canonical bytes: identical bytes are an idempotent
  success that leaves the existing file untouched; differing bytes are a loud
  `StoreIoError::Integrity` naming the marker's snapshot, and the existing file is never
  replaced. The file is keyed by the marker's snapshot hash, and a marker on disk is
  never overwritten in place.
- `write_attempt_marker(root: &std::path::Path, owner_token: &str, marker:
  &store_txn_core::AttemptMarker) -> Result<(), StoreIoError>` writes the attempt
  marker's canonical bytes to `attempts/<owner_token>.json` through an atomic temp
  write, a file fsync, a rename, and a directory fsync, in that order. The attempt
  marker is the one marker the transaction deliberately replaces in place, atomically,
  once per fallible step, so this write is a replacing atomic rename by design; the
  bytes on disk are exactly the core's canonical bytes for that marker, and the file is
  keyed by the owner token.
- `read_commit_marker(root, snapshot)` and `read_attempt_marker(root, owner_token)`
  read those files and parse them back into the core's types, surfacing a parse
  failure of a commit marker as a loud `StoreIoError::Corrupt` naming the marker;
  they never silently drop a marker they cannot parse.

Markers are immutable and per-transaction: this module never overwrites an existing
commit marker in place and never writes a commit marker whose snapshot names a
finished install; the deliberate pre-HEAD window is honored by writing the marker
before the HEAD rename during a commit.

## Installation and the installed stamp

Expose `install_to_head(root: &std::path::Path, live_tree: &std::path::Path) ->
Result<(), StoreIoError>`, the monotonic stabilized installer. It reads HEAD as the
target snapshot S, reads the `INSTALLED` stamp (absent means nothing installed yet),
diffs the stamped snapshot's tree against S with `store_tree::diff_trees`, obtains
the ordered install steps from `store_txn_core::plan_install_steps`, applies every
step to the live tree (each file install is a copy of the object payload to a
same-directory temp file, an fsync, and an atomic rename; deletions and new
directory entries are followed by their parent-directory fsyncs; mode changes are
followed by an fsync of the affected file), and only after every step of S is
durable writes the `INSTALLED` stamp equal to S through a temp write, a file fsync,
a rename, and a directory fsync. The stamp is written last, so it never certifies
files that are not durably in place; after writing it the installer re-reads HEAD and
loops when HEAD moved past S, so a slow installer never regresses newer work and the
live tree is never a mix of two snapshots at rest. All steps are idempotent, so a
crash mid-install is repaired by reinstalling the diff between `INSTALLED` and HEAD.

Every object the installer reads to materialize the live tree lies on the authority
path, and the installer's verification of that path is total and precedes its first
write to the live tree. First it reads and checks the structural authority objects:
the target snapshot S, each module state S's root names, and each generated tree those
states name are checked with `store_hash::verify_object` against the name they are
filed under and validated with their owning validator
(`store_objects::validate_snapshot`, `store_objects::validate_module_state`, and the
tree's own verification). It then obtains the full ordered install step list from
`store_txn_core::plan_install_steps` over the verified tree diff and, before it applies
a single step, preflights every file payload the plan will materialize: for every
planned `writeFile` step, the payload object named by that step's content hash must be
present in the store, must verify against that name with `store_hash::verify_object`,
and must be of kind exactly `store_hash::ObjectKind::Blob`. This payload preflight
walks the entire planned step list to completion before the first payload byte is
written to the live tree, so a healthy payload that sorts before a failing one is never
installed: if any planned step's payload is absent, fails to verify, or is not a
`Blob`, the whole install aborts before any earlier step's payload is applied. Any
object on this authority path, structural or payload, that is absent, whose bytes fail
to verify, whose kind is wrong, or that fails validation aborts the install with
`StoreIoError::Integrity` naming the offending object, before a single install step is
applied and before the `INSTALLED` stamp is written. An abort leaves the live tree and
the `INSTALLED` stamp exactly as they were, byte for byte; the installer never swallows
a missing, corrupt, or wrong-kind authority or payload object into an empty or partial
diff, never applies a partial set of steps, and never certifies an incomplete or
corrupt install by stamping over a diff whose structure it could not fully and validly
read or whose every payload it could not first verify.

## Startup recovery

Expose `recover(root: &std::path::Path, live_tree: &std::path::Path, this_host:
&str, is_alive: &dyn Fn(u64) -> bool) -> Result<(), StoreIoError>`, the pass every
command runs at startup. Under the install lock it enumerates the commit markers, and
for each one it decides an action through the pure core rather than deciding policy
itself:

1. Compute whether the marker's snapshot is HEAD or an ancestor of HEAD by walking
   the snapshot spine (parents and seq) through this module's provider, using
   `store_objects::Snapshot`. The walk reads only snapshot objects, and a snapshot it
   cannot load is the genesis boundary: when a candidate snapshot is itself unloadable
   the walk carries no sequence floor and descends the full spine, so it dequeues the
   genesis sentinel parent, finds that parent absent from the store, and terminates
   with a clean non-ancestor answer rather than erroring. A marker keyed by a snapshot
   the store never published is therefore judged a non-ancestor at the genesis
   boundary, not a load failure.
2. Determine whether the marker's owner is live: read the owner's lock file, parse it
   with `store_txn_core::parse_lock`, and, for a parsed lock, ask
   `store_txn_core::liveness_decision` with the lock's host, `this_host`, and the
   injected `is_alive` probe over the lock's pid; a lock on a foreign host is never
   judged dead and its owner is treated as live for the purpose of leaving the marker
   alone. Liveness is never decided by the mere presence of a lock file, by a wall
   clock, or by shelling out to a process tool.
3. Call `store_txn_core::classify_marker` with the ancestor and liveness facts and
   act on its verdict: a roll-forward-and-delete verdict runs `install_to_head` and
   then deletes the marker; a leave verdict leaves the marker in place; a
   delete-and-collect verdict deletes the marker and lets the janitor collect its
   objects.

Recovery is idempotent: every action is either an idempotent install step or an
atomic delete, so rerunning recovery converges.

A dead writer's in-flight attempt marker is not converted into a private sentinel
file: this disk shell never writes a stand-in such as an `attempts/<attempt
id>.interrupted` file and never treats such a file as a store event. The recorded
`interrupted` outcome is a real content-addressed event, allocated an ordinal and
recorded through a normal commit by the commit layer that sits above this shell, so a
crashed attempt becomes a queryable event rather than anonymous litter. This shell's
part is to surface the dead-owner attempt marker and its
`store_txn_core::attempt_disposition` verdict (an in-flight record yields an
interrupted event, a completed record yields none), keyed by attempt id so a crash
between the event's commit and the marker's deletion cannot fabricate a duplicate; it
never fabricates the event itself.

## The janitor

Expose `janitor(root: &std::path::Path, this_host: &str, is_alive: &dyn Fn(u64) ->
bool) -> Result<(), StoreIoError>`. Under its own lock it deletes `tmp/` entries,
dead-owner attempt markers, dead non-ancestor commit markers, and unreferenced objects
owned by dead writers. It judges a marker's owner exactly as recovery does: it parses
the owner's lock with `store_txn_core::parse_lock` and applies
`store_txn_core::liveness_decision` with the lock's host, `this_host`, and the injected
`is_alive` probe, never by the mere presence of the lock file; a dead-local owner's
non-ancestor marker is collected and a foreign-host owner's marker is left, because a
foreign host is never judged dead. The ancestry judgment is the same spine walk and
the same genesis boundary recovery uses. Like recovery, the janitor never invents a
sentinel file to stand in for an `interrupted` event: the event is recorded through a
normal commit by the layer above, and the janitor collects the dead-owner attempt
marker only after that event exists. In this module's tested surface the janitor
unconditionally clears `tmp/` staging scratch.

## Dead-attempt surfacing and marker cleanup

This section is additive over the committed shell and gives the commit layer above this
shell the two things it needs to discharge the interrupted-event obligation without ever
writing a store file by hand: a read-only enumeration of the attempt markers the store
holds together with each owner's liveness verdict, and two idempotent cleanup primitives
for the markers a landed transaction or a completed conversion must remove. Recovery and
the janitor keep their committed commit-marker scope untouched; this is the separate
read-and-cleanup surface the commit layer drives.

Expose a public struct `SurfacedAttempt` (deriving `Debug`, `Clone`, `PartialEq`, `Eq`),
one attempt marker the store holds paired with the facts the commit layer decides on.
Public fields:

- `owner_token: String`, the token the marker is keyed by under `attempts/`, exactly the
  filename stem of `attempts/<owner token>.json`. It is the token the commit layer passes
  back to `delete_attempt_marker` after it converts or cleans up the marker.
- `marker: store_txn_core::AttemptMarker`, the parsed marker record, its bytes read back
  through the core's canonical type exactly as `read_attempt_marker` parses it, so the
  commit layer reads the marker's `attempt_id`, `operation`, `module`, `target`, `state`,
  and `diagnostics` from the core's type and never re-parses the bytes itself.
- `owner_live: bool`, the owner-liveness verdict for this marker, judged exactly as
  recovery and the janitor judge a marker owner: the owner's lock is the file
  `locks/<owner token>.lock`; an absent lock is a dead owner (`false`), a lock that fails
  to parse is a stale-eligible owner that is never judged dead here (`true`), and a parsed
  lock is judged with `store_txn_core::liveness_decision` over the lock's host, `this_host`,
  and the injected `is_alive` probe of the lock's pid, `true` for a `Live` or `ForeignHost`
  verdict and `false` only for a `Dead` verdict. This is the same owner-liveness decision
  the committed recovery and janitor apply to a marker owner, computed here without
  deleting or mutating anything.

Expose `surface_attempt_markers(root: &std::path::Path, this_host: &str, is_alive: &dyn
Fn(u64) -> bool) -> Result<Vec<SurfacedAttempt>, StoreIoError>`, a read-only pass that
enumerates the attempt markers under `attempts/` and returns one `SurfacedAttempt` per
marker. It enumerates the `attempts/` directory keys, and a store with no `attempts/`
directory or no markers yields an empty list. For each key in ascending key order it reads
and parses the marker through the core's canonical type exactly as `read_attempt_marker`
does, surfacing a parse failure as a loud `StoreIoError::Corrupt` naming the owner token,
and judges the owner's liveness as the `owner_live` field above describes. The returned
vector is ordered by owner token ascending, deterministically, so the commit layer sees a
stable order. This pass reads only: it deletes no marker, writes no marker, and moves no
HEAD; it never converts a marker into an event and never fabricates a sentinel, exactly as
this shell's recovery contract already forbids. The commit layer that sits above this
shell reads the surfaced markers, decides each one's disposition through
`store_txn_core::attempt_disposition`, records any interrupted event through a normal
commit, and then removes the handled marker through `delete_attempt_marker` below.

Expose `delete_attempt_marker(root: &std::path::Path, owner_token: &str) -> Result<(),
StoreIoError>`, which removes the attempt marker keyed by `owner_token` at
`attempts/<owner token>.json`. The delete is atomic and idempotent: removing a marker that
is already absent is a success that returns `Ok(())`, so a crash between an interrupted
event's commit and this delete is repaired by rerunning the delete, and a converted or
completed marker is cleaned up exactly once observationally. It removes only the one keyed
attempt marker file and touches no other store state.

Expose `delete_commit_marker(root: &std::path::Path, snapshot: &str) -> Result<(),
StoreIoError>`, which removes the commit marker keyed by `snapshot` at
`markers/<snapshot>.json`. Like the attempt-marker delete it is atomic and idempotent:
removing a commit marker that is already absent returns `Ok(())`, so the deliberate
post-install marker delete a landed commit performs is safe to rerun after a crash. It
removes only the one keyed commit marker file and touches no other store state, and it
never moves HEAD, never touches the `INSTALLED` stamp, and never collects an object.

## Hermetic staging

Expose `stage_object_payload(root: &std::path::Path, staging: &std::path::Path,
name: &str) -> Result<std::path::PathBuf, StoreIoError>`, which materializes an
object's payload into a staging tree by copying the payload bytes into a new file,
never by hardlinking the store object into a writable tree. A staged file and its
store object are always distinct inodes, so a mutation of a staged file can never
reach the published object. Staging copies payload bytes out of store objects, seeds
a build-local lockfile, and projects the workspace manifest; those broader steps are
build-local ephemera by `store_txn_core::classify_path` and never enter the store.

## The error type

Expose a public enum `StoreIoError` (deriving `Debug`) with exactly these variants:

- `Io(String)`: an underlying filesystem error, carrying a human-readable context
  string.
- `Integrity(String)`: an already-present object whose bytes fail to verify against
  the expected name, carrying the offending object name. Publication never degrades a
  mismatch into a silent replacement.
- `HeadConflict { expected: Option<String>, found: Option<String> }`: a
  compare-and-set whose expected prior HEAD does not match the current HEAD, carrying
  both values; the HEAD is left unchanged.
- `Corrupt(String)`: a marker file whose bytes fail to parse into the decision
  core's type, carrying the marker's key. Recovery never silently drops a marker it
  cannot parse.

## Fixtures the tests pin

Every case builds its store in a fresh temporary directory, performs the case's one
operation, and asserts the pinned observable. No fixture reads a wall clock or draws
a random value: owner tokens are the literal `tok-aaaa`, every hash is a pinned
literal, and the process-liveness probe is a fixed predicate supplied by the case,
never a real clock, a thread race, or a process query. The object names and envelope byte strings below are the exact values the
reference computation `store-io-ref.py` pins; each is the store_hash envelope of its
payload and the SHA-256 name of that envelope.

Pinned object constants:

- **BLOB1**: a `blob` whose payload is the twenty-one bytes `The greeting module.`
  followed by one newline. Its envelope bytes are exactly
  `napl-store blob v1 21` then one newline then `The greeting module.` then one
  newline, and its name is
  `0965493c60ab6b118535fc59c5a793c753295acd9fd8d75e084288459624fe93`.
- **BLOB2**: a `blob` whose payload is the six bytes `other` followed by one newline.
  Its name is
  `ee9b438b4cf07aa2fd3296dcef33b8c72f6c78bd2571ef9f430a4813f080b98d`. It is the
  mismatched-bytes source for the integrity case only.
- **SNAP0**: a `snapshot` whose canonical payload is exactly
  `{"parents":["9999999999999999999999999999999999999999999999999999999999999999"],"root":{},"seq":0}` followed by one newline. Its envelope bytes are
  `napl-store snapshot v1 99` then one newline then that payload, and its name is
  `b7281259c1fa6f5b9fa3b295d6ee09705ddb02a3387bdd111888d697b63a4242`. This is the
  seq-zero genesis snapshot: its single parent
  `9999999999999999999999999999999999999999999999999999999999999999` is a symbolic
  ancestor that is never published in any fixture store, so a spine walk that reaches
  SNAP0 follows that parent to an absent object and terminates at the genesis
  boundary rather than erroring.
- **SNAP1**: a `snapshot` whose canonical payload is
  `{"parents":["b7281259c1fa6f5b9fa3b295d6ee09705ddb02a3387bdd111888d697b63a4242"],"root":{},"seq":1}`
  followed by one newline, a child of SNAP0 at seq one. Its name is
  `289f591aec3ebd915526648ad486d6b028dca5200e9c392b7fdaf4c498f6ec09`.
- **THREES**: the sixty-four-character all-threes hash
  `3333333333333333333333333333333333333333333333333333333333333333`, a snapshot name
  never published as an object in any fixture store. It keys the genesis-boundary
  recovery marker whose candidate snapshot is unloadable.
- **FOURS**: the sixty-four-character all-fours hash
  `4444444444444444444444444444444444444444444444444444444444444444`, a generated-tree
  name a module state references. The object filed under it in the corrupt-tree fixture
  does not verify to it.
- **CORRUPT_TREE**: a `tree` object whose payload is the eight bytes `corrupt` followed
  by one newline, so its envelope bytes are `napl-store tree v1 8` then one newline then
  `corrupt` then one newline. Its true name is
  `88d1a2f9d9f9b4293f90ff789723e66b9cd973d9edffb955d736a7e840766d6e`, not FOURS, so an
  object holding these bytes filed at FOURS's fan-out path fails verification against
  FOURS.

Pinned marker constants (reused verbatim from the `store_txn_core` corpus, which
owns their canonical serialization; this module writes and reads the same bytes):

- **COMMIT_M**: the `CommitMarker` with domain `greeting`, owner `tok-aaaa`,
  snapshot the sixty-four-character all-ones hash
  `1111111111111111111111111111111111111111111111111111111111111111`, and one
  install step, a `writeFile` of path `greeting/src/lib.rs` at mode `33188` with hash
  the all-twos hash
  `2222222222222222222222222222222222222222222222222222222222222222`. Its canonical
  bytes are exactly
  `{"domain":"greeting","owner":"tok-aaaa","snapshot":"1111111111111111111111111111111111111111111111111111111111111111","steps":[{"hash":"2222222222222222222222222222222222222222222222222222222222222222","mode":33188,"op":"writeFile","path":"greeting/src/lib.rs"}]}`
  followed by one newline.
- **ATTEMPT_M**: the in-flight `AttemptMarker` with attempt id `att-0001`, empty
  diagnostics, module `greeting`, operation `agent-run`, state `inFlight`, target
  `rust`. Its canonical bytes are exactly
  `{"attemptId":"att-0001","diagnostics":[],"module":"greeting","operation":"agent-run","state":"inFlight","target":"rust"}`
  followed by one newline.
- **COMMIT_M2**: a second `CommitMarker` keyed by the same all-ones snapshot as COMMIT_M
  but with owner `tok-bbbb` and no install steps, so it differs from COMMIT_M. Its
  canonical bytes are exactly
  `{"domain":"greeting","owner":"tok-bbbb","snapshot":"1111111111111111111111111111111111111111111111111111111111111111","steps":[]}`
  followed by one newline. It is the conflicting-marker source for the commit-marker
  no-replace case only.

The store fixtures, each built in its own tempdir:

- **READ_BLOB**: a store holding BLOB1 at its fan-out path. The provider queries
  BLOB1's name and returns BLOB1's envelope bytes.
- **READ_SNAPSHOT**: a store holding SNAP0 at its fan-out path. The provider queries
  SNAP0's name and returns SNAP0's envelope bytes.
- **READ_ABSENT**: a store holding BLOB1 only. The provider queries the all-zero
  sixty-four-hex name, absent from the store, and returns `None`.
- **READ_HEAD_PRESENT**: a store whose `HEAD` file holds SNAP0's name followed by one
  newline. `head_snapshot_hash` returns SNAP0's name with no newline.
- **READ_HEAD_ABSENT**: a store with no `HEAD` file. `head_snapshot_hash` returns
  `None`.
- **PARITY**: a store holding BLOB1 and SNAP0 at their fan-out paths with `HEAD` at
  SNAP0. An in-memory provider is built from the same two objects and the same head.
  The two providers are queried for BLOB1's name, SNAP0's name, the all-zero absent
  name, and the head, and every answer is equal between them.
- **PUBLISH_NEW**: an empty store. `publish_object` publishes a `blob` with BLOB1's
  payload under owner token `tok-aaaa`. It returns BLOB1's name, and the file at
  BLOB1's fan-out path holds BLOB1's exact envelope bytes.
- **PUBLISH_IDEMPOTENT**: a store already holding BLOB1 at its fan-out path.
  `publish_object` publishes a `blob` with BLOB1's payload again under owner token
  `tok-aaaa`. It returns BLOB1's name and leaves the existing object's bytes
  untouched.
- **PUBLISH_MISMATCH**: a store whose file at BLOB1's fan-out path holds BLOB2's
  envelope bytes instead of BLOB1's, a corruption. `publish_object` publishing
  BLOB1's payload reads the existing bytes, fails verification against BLOB1's name,
  and returns `StoreIoError::Integrity` naming BLOB1, replacing nothing.
- **SET_HEAD**: an empty store. `write_head` writes SNAP0's name; the `HEAD` file
  then holds SNAP0's name followed by one newline.
- **CAS_SUCCESS**: a store whose `HEAD` holds SNAP0's name.
  `compare_and_set_head` with expected SNAP0 and next SNAP1 succeeds; the `HEAD` file
  then holds SNAP1's name followed by one newline.
- **CAS_CONFLICT**: a store whose `HEAD` holds SNAP0's name.
  `compare_and_set_head` with expected the all-zero sixty-four-hex name (which HEAD
  does not hold) and next SNAP1 returns `StoreIoError::HeadConflict`, and the `HEAD`
  file still holds SNAP0's name followed by one newline.
- **COMMIT_MARKER**: an empty store. `write_commit_marker` writes COMMIT_M; the file
  at `markers/1111111111111111111111111111111111111111111111111111111111111111.json`
  holds COMMIT_M's canonical bytes.
- **ATTEMPT_MARKER**: an empty store. `write_attempt_marker` writes ATTEMPT_M under
  owner token `tok-aaaa`; the file at `attempts/tok-aaaa.json` holds ATTEMPT_M's
  canonical bytes.
- **INSTALL_STAMP**: a store whose `HEAD` holds SNAP0's name and whose live tree the
  installer materializes. After `install_to_head` the `INSTALLED` stamp holds
  SNAP0's name followed by one newline.
- **RECOVER_ANCESTOR**: a store whose `HEAD` holds SNAP1's name, whose `INSTALLED`
  stamp holds SNAP0's name, and which carries a commit marker keyed by SNAP0 (an
  ancestor of SNAP1 by the spine). `recover` rolls the installed stamp forward to
  SNAP1 and deletes the SNAP0 marker; after recovery the SNAP0 marker file is absent
  and the `INSTALLED` stamp holds SNAP1's name followed by one newline.
- **RECOVER_FOREIGN**: a store whose `HEAD` holds SNAP0's name and which carries a
  commit marker keyed by SNAP1 (not an ancestor of SNAP0), whose owner lock names a
  host different from `this_host`. Because a foreign-host owner is never judged dead,
  `recover` leaves the SNAP1 marker in place; after recovery the SNAP1 marker file is
  still present.
- **JANITOR_TMP**: a store whose `tmp/` directory holds a scratch entry. After
  `janitor` the `tmp/` directory holds no entries.
- **STAGE_INODE**: a store holding BLOB1 at its fan-out path.
  `stage_object_payload` materializes BLOB1's payload into a staging tree; the staged
  file and the store object file have distinct inode numbers.
- **CAS_LOCK_HELD**: a store whose `HEAD` holds SNAP0's name.
  `compare_and_set_head_observed` with expected SNAP0 and next SNAP1 runs with an
  observer that records whether `locks/HEAD.lock` exists when it is called. The observer
  finds the lock present; after the call returns, `locks/HEAD.lock` is absent and the
  `HEAD` file holds SNAP1's name followed by one newline.
- **CAS_SERIALIZED_LOSER**: a store whose `HEAD` holds SNAP0's name. Two
  `compare_and_set_head` calls run one after the other, both with expected SNAP0 and
  next SNAP1. The first succeeds and moves HEAD to SNAP1. The second re-reads HEAD under
  the same HEAD lock, finds SNAP1 rather than the expected SNAP0, and returns
  `StoreIoError::HeadConflict` carrying expected SNAP0's name and found SNAP1's name;
  after both calls the `HEAD` file still holds SNAP1's name followed by one newline and
  `locks/HEAD.lock` is absent.
- **STEAL_SUCCESS**: a store whose `locks/greeting.lock` holds a stale lock owned on
  `this_host` whose pid the `is_alive` probe reports dead, with no janitor lock present.
  `acquire_lock` for the name `greeting` on `this_host` with that probe steals the stale
  lock: afterward the file `locks/greeting.lock.stolen` exists, the stale lock renamed
  aside, and `locks/greeting.lock` exists, the freshly acquired lock.
- **STEAL_BLOCKED**: a store whose `locks/greeting.lock` holds the same stale dead-local
  lock, but whose `locks/janitor.lock` is already held by an owner on a foreign host,
  which is never stealable, so the janitor lock cannot be taken. `acquire_lock` for
  `greeting` on `this_host` does not steal: `locks/greeting.lock.stolen` is absent, the
  stale `locks/greeting.lock` still holds its original bytes, and the call returns
  `StoreIoError::Io`.
- **COMMIT_MARKER_REPUBLISH_IDENTICAL**: a store already holding COMMIT_M at
  `markers/1111111111111111111111111111111111111111111111111111111111111111.json`.
  `write_commit_marker` writes COMMIT_M again; the call succeeds idempotently and the
  file still holds COMMIT_M's canonical bytes, unchanged.
- **COMMIT_MARKER_CONFLICT**: a store already holding COMMIT_M at
  `markers/1111111111111111111111111111111111111111111111111111111111111111.json`.
  `write_commit_marker` of COMMIT_M2, a different commit marker keyed by the same
  all-ones snapshot, returns `StoreIoError::Integrity` naming the all-ones snapshot and
  replaces nothing: the file still holds COMMIT_M's original canonical bytes.
- **INSTALL_MISSING_MODULE_STATE**: a store whose `HEAD` holds a snapshot S, published
  as a snapshot object, whose root names the greeting module with a module-state hash
  absent from the store, and with no `INSTALLED` stamp. `install_to_head` reads S, finds
  the named module-state object absent, and aborts with `StoreIoError::Integrity` before
  any install step; afterward the `INSTALLED` stamp is absent and the live tree holds no
  files.
- **INSTALL_CORRUPT_TREE**: a store whose `HEAD` holds a snapshot S, published as a
  snapshot object, whose root names the greeting module with a valid module-state object
  present, that module-state naming its generated tree under FOURS, the object at FOURS's
  fan-out path holding CORRUPT_TREE's bytes, which do not verify to FOURS, and with no
  `INSTALLED` stamp. `install_to_head` reads S and the module-state, reads the generated
  tree object, finds it fails to verify against FOURS, and aborts with
  `StoreIoError::Integrity` before any install step; afterward the `INSTALLED` stamp is
  absent and the live tree holds no files.
- **RECOVER_GENESIS_PARENT**: a store holding SNAP0 and SNAP1 as objects, `HEAD` at
  SNAP1, no `INSTALLED` stamp, and a commit marker keyed by THREES, never published as an
  object, whose owner lock names a foreign host. `recover` computes ancestry for the
  THREES marker: because the THREES candidate is itself unloadable the walk carries no
  sequence floor and descends HEAD (SNAP1) to SNAP0 to the genesis sentinel parent,
  dequeues that absent parent, and returns a clean non-ancestor answer; the foreign-host
  owner is treated as live, so the marker is left. After recovery the THREES marker file
  at `markers/3333333333333333333333333333333333333333333333333333333333333333.json` is
  still present, `HEAD` still holds SNAP1's name, and no `INSTALLED` stamp exists. This is
  the fixture that forces the genesis-parent dequeue: unlike RECOVER_FOREIGN, whose marker
  is keyed by the published SNAP1 so the walk prunes at SNAP0 by sequence floor and never
  reaches the boundary, this marker's key is unpublished, so the walk must descend the
  full spine to the absent genesis parent.
- **JANITOR_DEAD_LOCAL_COLLECTS**: a store holding SNAP0 and SNAP1 as objects, `HEAD` at
  SNAP0, and a commit marker keyed by SNAP1, not an ancestor of SNAP0 by the spine, whose
  owner lock names `this_host` and whose pid the `is_alive` probe reports dead. `janitor`
  on `this_host` with that probe judges the owner dead by the liveness decision and the
  marker a non-ancestor, and collects it: after the janitor the SNAP1 marker file is
  absent.
- **JANITOR_FOREIGN_LEAVES**: the same store shape but the owner lock names a foreign
  host. `janitor` judges the foreign-host owner live, so it leaves the non-ancestor
  marker: after the janitor the SNAP1 marker file is still present.

The three payload-preflight fixtures share one shape and differ only in the failing
payload. Each store holds a valid generated tree for the greeting module naming
exactly two files in ascending name order, both at mode `33188`: `a.rs` whose blob is
BLOB1, which is published at BLOB1's fan-out path and is a healthy payload, and `b.rs`
whose blob is the failing reference the fixture names. The tree is published as a tree
object at its own name; a valid module state names that tree as its `rust` generated
tree and is published at its own name; a snapshot S names the greeting module with that
module state, is published as a snapshot object, `HEAD` holds S, and there is no
`INSTALLED` stamp. In install-step order `greeting/a.rs` sorts before `greeting/b.rs`,
so a healthy BLOB1 for `a.rs` is planned before the failing payload for `b.rs`; a
lazy installer that verified payloads only as it wrote them would materialize
`greeting/a.rs` and only then fail on `b.rs`. Because the installer preflights every
planned payload before writing any, all three fixtures leave the live tree with no
files and no `INSTALLED` stamp.

- **INSTALL_PAYLOAD_ABSENT**: the `b.rs` entry names BLOB2's blob name, and BLOB2 is
  never published, so its payload object is absent. `install_to_head` preflights the
  planned payloads, finds BLOB2's object absent, and aborts with
  `StoreIoError::Integrity` naming BLOB2's name before any step; afterward the
  `INSTALLED` stamp is absent, the live tree holds no files, and in particular
  `greeting/a.rs` was never written even though BLOB1 is present.
- **INSTALL_PAYLOAD_CORRUPT**: the `b.rs` entry names FOURS, and the object filed at
  FOURS's fan-out path holds BLOB2's envelope bytes, which verify to BLOB2's name and
  not to FOURS. `install_to_head` preflights the planned payloads, reads the object at
  FOURS, finds it fails to verify against FOURS, and aborts with
  `StoreIoError::Integrity` naming FOURS before any step; afterward the `INSTALLED`
  stamp is absent, the live tree holds no files, and `greeting/a.rs` was never written.
- **INSTALL_PAYLOAD_WRONG_KIND**: the `b.rs` entry names SNAP0, and SNAP0 is published
  as a snapshot object at its fan-out path, so the name resolves to an object that
  verifies but whose kind is `snapshot`, not `blob`. `install_to_head` preflights the
  planned payloads, reads SNAP0, finds it is not a `store_hash::ObjectKind::Blob`, and
  aborts with `StoreIoError::Integrity` naming SNAP0's name before any step; afterward
  the `INSTALLED` stamp is absent, the live tree holds no files, and `greeting/a.rs`
  was never written.

The dead-attempt surfacing and marker-cleanup fixtures reuse ATTEMPT_M and COMMIT_M
verbatim and add one owner-lock shape per liveness verdict. Every owner lock is a
`store_txn_core::LockFile` written at `locks/<owner token>.lock` as the core's canonical
lock bytes, its pid judged only by the fixed `is_alive` predicate the case supplies, never
by a real process query; `this_host` is a fixed host identifier the case supplies:

- **SURFACE_DEAD**: a store holding ATTEMPT_M at `attempts/tok-aaaa.json` and an owner lock
  at `locks/tok-aaaa.lock` naming `this_host` and a pid the `is_alive` probe reports dead.
  `surface_attempt_markers(root, this_host, is_alive)` returns exactly one `SurfacedAttempt`
  whose `owner_token` is `tok-aaaa`, whose `marker` is ATTEMPT_M (its `attempt_id`
  `att-0001`), and whose `owner_live` is `false`.
- **SURFACE_LIVE**: the same store but the owner lock's pid the `is_alive` probe reports
  alive on `this_host`. The one returned `SurfacedAttempt`'s `owner_live` is `true`.
- **SURFACE_FOREIGN**: the same store but the owner lock names a host different from
  `this_host`. The one returned `SurfacedAttempt`'s `owner_live` is `true`, because a
  foreign-host owner is never judged dead.
- **SURFACE_NO_LOCK**: a store holding ATTEMPT_M at `attempts/tok-aaaa.json` with no
  `locks/tok-aaaa.lock` file at all. The one returned `SurfacedAttempt`'s `owner_live` is
  `false`, an absent owner lock being a dead owner.
- **SURFACE_MALFORMED**: a store holding ATTEMPT_M at `attempts/tok-aaaa.json` and a
  `locks/tok-aaaa.lock` whose bytes are not a parseable `store_txn_core::LockFile`. The one
  returned `SurfacedAttempt`'s `owner_live` is `true`, a malformed lock being stale-eligible
  yet never judged dead by this read.
- **SURFACE_EMPTY**: a store with no `attempts/` directory. `surface_attempt_markers`
  returns an empty vector.
- **SURFACE_TWO**: a store holding ATTEMPT_M at `attempts/tok-aaaa.json` and a second
  in-flight attempt marker (ATTEMPT_M's bytes) at `attempts/tok-bbbb.json`, each with a
  dead-local owner lock at its own `locks/<token>.lock`. `surface_attempt_markers` returns
  two `SurfacedAttempt`s whose `owner_token`s are `tok-aaaa` then `tok-bbbb`, in that
  ascending order.
- **SURFACE_CORRUPT**: a store whose `attempts/tok-aaaa.json` holds bytes that do not parse
  into a `store_txn_core::AttemptMarker`. `surface_attempt_markers` returns
  `StoreIoError::Corrupt` naming the owner token `tok-aaaa`, dropping no marker silently.
- **DELETE_ATTEMPT_PRESENT**: a store holding ATTEMPT_M at `attempts/tok-aaaa.json`.
  `delete_attempt_marker(root, "tok-aaaa")` succeeds and the file at `attempts/tok-aaaa.json`
  is afterward absent.
- **DELETE_ATTEMPT_ABSENT**: a store with no `attempts/tok-aaaa.json`.
  `delete_attempt_marker(root, "tok-aaaa")` succeeds idempotently and the file at
  `attempts/tok-aaaa.json` is afterward absent.
- **DELETE_COMMIT_PRESENT**: a store holding COMMIT_M at
  `markers/1111111111111111111111111111111111111111111111111111111111111111.json`.
  `delete_commit_marker(root, "1111111111111111111111111111111111111111111111111111111111111111")`
  succeeds and that marker file is afterward absent.
- **DELETE_COMMIT_ABSENT**: a store holding no commit marker at the all-ones snapshot.
  `delete_commit_marker(root, "1111111111111111111111111111111111111111111111111111111111111111")`
  succeeds idempotently and that marker file is afterward absent.

## Test and code discipline

The frontmatter test suite is a contract, not a sketch. Each case in it is realized
by its own dedicated test function that exercises only that case, so the number of
dedicated tests is at least the number of frontmatter cases. Never fold two or more
cases into one shared test, and a single test that loops over a table of inputs never
counts as the dedicated test any of those inputs requires: such a combined test may
exist only as an extra. Cases that differ only in their input or in the property
asserted are still distinct cases, each owed its own dedicated test.

Enumerate the case families by name, each owed its own dedicated verbatim test. The
provider read cases: the present-blob read READ_BLOB, the present-snapshot read
READ_SNAPSHOT, the absent-name read READ_ABSENT, the present-head read
READ_HEAD_PRESENT, the absent-head read READ_HEAD_ABSENT, and the in-memory parity
case PARITY, each its own test. The publication cases: the new-object name case and
the new-object bytes case, both over PUBLISH_NEW but asserting different observables
and therefore two distinct tests; the idempotent PUBLISH_IDEMPOTENT case; and the
integrity PUBLISH_MISMATCH case. The HEAD cases: the SET_HEAD bytes case, the
CAS_SUCCESS bytes case, the CAS_CONFLICT error case and the CAS_CONFLICT
head-unchanged case, the last two over the same fixture but asserting the error and
the untouched HEAD respectively and therefore two distinct tests. The marker cases:
the COMMIT_MARKER bytes case and the COMMIT_MARKER path case, and the ATTEMPT_MARKER
bytes case and the ATTEMPT_MARKER path case, each its own test. The installer stamp
case INSTALL_STAMP. The recovery cases: the RECOVER_ANCESTOR marker-deleted case and
the RECOVER_ANCESTOR installed-advanced case, over the same fixture but asserting
different observables and therefore two distinct tests, and the RECOVER_FOREIGN
leave case. The janitor case JANITOR_TMP. The staging inode case STAGE_INODE.

The design-fix cases, each owed its own dedicated verbatim test. The HEAD-lock cases:
CAS_LOCK_HELD, whose observer sees `locks/HEAD.lock` present during the critical section
and which additionally asserts the lock file absent after return and the `HEAD` file
holding SNAP1's name; and CAS_SERIALIZED_LOSER, whose second serialized compare-and-set
returns `StoreIoError::HeadConflict` and which additionally asserts the conflict carries
expected SNAP0's name and found SNAP1's name, the `HEAD` file still holding SNAP1's name,
and `locks/HEAD.lock` absent. The lock-steal cases: STEAL_SUCCESS, which asserts the
renamed-aside `locks/greeting.lock.stolen` present and additionally the fresh
`locks/greeting.lock` present; and STEAL_BLOCKED, which asserts
`locks/greeting.lock.stolen` absent and additionally the stale lock's original bytes
unchanged and a `StoreIoError::Io` return. The commit-marker no-replace cases:
COMMIT_MARKER_REPUBLISH_IDENTICAL, which asserts the marker file still holds COMMIT_M's
canonical bytes after an idempotent rewrite; and COMMIT_MARKER_CONFLICT, which asserts
`StoreIoError::Integrity` naming the all-ones snapshot and additionally that the marker
file still holds COMMIT_M's original bytes, proving the conflicting COMMIT_M2 replaced
nothing. The installer-abort cases: INSTALL_MISSING_MODULE_STATE and INSTALL_CORRUPT_TREE,
each asserting `StoreIoError::Integrity` and additionally that the `INSTALLED` stamp is
absent and the live tree holds no files, proving no step ran and no stamp was written. The
genesis-boundary recovery case RECOVER_GENESIS_PARENT, which asserts the THREES marker
still present and additionally that `HEAD` still holds SNAP1's name and no `INSTALLED`
stamp exists, and whose fixture keys its marker by an unpublished snapshot so the walk
actually dequeues the genesis parent, distinct from RECOVER_FOREIGN, which prunes at SNAP0
and never reaches that boundary. The janitor liveness cases: JANITOR_DEAD_LOCAL_COLLECTS,
which asserts the SNAP1 marker absent after a dead-local-owner collection; and
JANITOR_FOREIGN_LEAVES, which asserts the SNAP1 marker present after a foreign-host-owner
leave. Each of these eleven is a distinct dedicated test, and none discharges another.

The payload-preflight cases, each owed its own dedicated verbatim test:
INSTALL_PAYLOAD_ABSENT, which asserts `StoreIoError::Integrity` naming BLOB2's name and
additionally that the `INSTALLED` stamp is absent and the live tree holds no files, so
the healthy BLOB1 for `greeting/a.rs` that sorts before the absent `b.rs` payload was
never written; INSTALL_PAYLOAD_CORRUPT, which asserts `StoreIoError::Integrity` naming
FOURS and additionally the `INSTALLED` stamp absent and the live tree holding no files;
and INSTALL_PAYLOAD_WRONG_KIND, which asserts `StoreIoError::Integrity` naming SNAP0's
name and additionally the `INSTALLED` stamp absent and the live tree holding no files,
proving the installer rejects a payload whose object verifies but is a snapshot rather
than a `store_hash::ObjectKind::Blob`. Each of these three is a distinct dedicated
test, each builds the two-file greeting tree its fixture names with a healthy BLOB1
payload sorted before the failing payload, and none discharges another. The
live-tree-holds-no-files assertion is the partial-write trap: it fails for any
installer that materializes the earlier healthy payload before verifying the later
failing one.

Inside a case's dedicated test, build exactly the store the case names, byte for
byte, perform exactly the one operation the case names, and assert its pinned
observable verbatim: no shorter or more convenient stand-in, no re-derivation of a
value the case pins as a literal, and no weakening of a pinned equality into an
`is_ok`, inequality-only, or recomputed check. Where a case pins envelope bytes, read
the bytes back from the store file or obtain them from `object_bytes` and compare to
the full literal, never a prefix. Where a case pins an object name, obtain it from
`publish_object`'s return or from `store_hash::object_name` over the case's payload
and compare to the literal. Where a case pins a HEAD, INSTALLED, marker, or attempt
file, read that exact file's bytes and compare to the full literal including its
single trailing newline. Where a case pins a path, assert the file exists at exactly
that path relative to the store root.

The byte-pinned literals, each transcribed verbatim and never paraphrased: BLOB1's
envelope `napl-store blob v1 21` then newline then `The greeting module.` then
newline; SNAP0's envelope `napl-store snapshot v1 99` then newline then
`{"parents":["9999999999999999999999999999999999999999999999999999999999999999"],"root":{},"seq":0}` then newline; BLOB1's name
`0965493c60ab6b118535fc59c5a793c753295acd9fd8d75e084288459624fe93`; SNAP0's name and
HEAD line `b7281259c1fa6f5b9fa3b295d6ee09705ddb02a3387bdd111888d697b63a4242`; SNAP1's
name and HEAD line `289f591aec3ebd915526648ad486d6b028dca5200e9c392b7fdaf4c498f6ec09`;
COMMIT_M's canonical bytes and ATTEMPT_M's canonical bytes as given above; the marker
path `markers/1111111111111111111111111111111111111111111111111111111111111111.json`;
and the attempt path `attempts/tok-aaaa.json`.

Named-substitution prohibitions for this module's confusable tokens are strict: never
read a HEAD literal where a case pins an INSTALLED literal or the reverse, never write
SNAP0's name where a case pins SNAP1's name or the reverse, never assert BLOB1's name
where a case pins BLOB2's name, never key a marker under `attempts/` where a case pins
`markers/` or the reverse, never write the owner token as anything but the literal
`tok-aaaa`, never substitute `object_bytes` where a case pins `head_snapshot_hash`,
and never assert a prefix or a length where a case pins full bytes. The two providers
in PARITY are compared for full equality on every queried name and on the head, never
by a subset or a spot check. The PUBLISH_NEW name case asserts only the returned name
and the PUBLISH_NEW bytes case asserts only the stored bytes, so neither discharges
the other; likewise the CAS_CONFLICT error case and the CAS_CONFLICT head-unchanged
case are separate, and the RECOVER_ANCESTOR marker-deleted case and its
installed-advanced case are separate.

The error cases assert their exact variant and never weaken it: the PUBLISH_MISMATCH
case asserts `StoreIoError::Integrity` and additionally that the existing object's
bytes are unchanged, proving the mismatch replaced nothing; the CAS_CONFLICT case
asserts `StoreIoError::HeadConflict` and, in its sibling case, that HEAD still holds
SNAP0's name. Neither error case is discharged by a mere `is_err`.

Closing mandate on one-to-one case fidelity. Every case in the frontmatter test suite
above, without exception, is realized by exactly one dedicated test that builds that
case's own store, performs that case's own operation, and asserts that case's own
pinned observable, neither narrower nor recomputed. A test that inspects a different
or narrower property than its case declares, that swaps in a lighter or neighboring
fixture, that weakens a pinned equality into an `is_ok` or inequality-only check, or
that reuses a sibling case's values, does not discharge the case and leaves it
untested. Two cases that share a fixture but assert different observables are two
separate cases, each owed its own verbatim test: the two PUBLISH_NEW cases never
discharge one another, the two CAS_CONFLICT cases never discharge one another, the two
COMMIT_MARKER cases never discharge one another, the two ATTEMPT_MARKER cases never
discharge one another, and the two RECOVER_ANCESTOR cases never discharge one another.
Supplemental tests beyond the suite are named for what they add and are never counted
as, nor substituted for, any suite case's dedicated test. The number of dedicated
tests is therefore at least the number of frontmatter cases, and each case above is
discharged by its own verbatim test.

The dead-attempt surfacing and marker-cleanup cases, each owed its own dedicated verbatim
test. The surfacing liveness cases SURFACE_DEAD, SURFACE_LIVE, SURFACE_FOREIGN,
SURFACE_NO_LOCK, and SURFACE_MALFORMED each build their one attempt marker and owner-lock
shape, run `surface_attempt_markers`, and assert the one returned `SurfacedAttempt`'s
`owner_live` verdict exactly, and SURFACE_DEAD additionally asserts the returned
`owner_token` is `tok-aaaa` and the returned `marker`'s `attempt_id` is `att-0001`, proving
the parsed record is carried back whole rather than a bool alone; none of these five
discharges another, each pins a distinct liveness verdict, and no verdict is weakened into
an `is_ok` or a length-only check. SURFACE_EMPTY asserts the returned vector is empty over a
store with no `attempts/` directory. SURFACE_TWO asserts the two returned `owner_token`s are
`tok-aaaa` then `tok-bbbb` in that order, proving the ascending owner-token order, and never
a set-membership check that would pass on either order. SURFACE_CORRUPT asserts
`StoreIoError::Corrupt` naming `tok-aaaa` and never weakens it into an `is_err` and never
lets the corrupt marker be silently dropped from the list. The delete cases
DELETE_ATTEMPT_PRESENT and DELETE_ATTEMPT_ABSENT each assert the attempt file at
`attempts/tok-aaaa.json` is absent after the delete, the present case proving the file is
removed and the absent case proving the idempotent success returns `Ok(())` over an already
absent file; DELETE_COMMIT_PRESENT and DELETE_COMMIT_ABSENT each assert the commit marker
file at the all-ones snapshot path is absent after the delete, the present case proving
removal and the absent case proving idempotent success. Each of these twelve is a distinct
dedicated test, and none discharges another; `surface_attempt_markers` writes and deletes
nothing, so a surfacing case that finds a marker removed or a lock rewritten does not
discharge its case and fails.

Write no explanatory line or block comments in the generated code, and no doc comment
on any private item. The crate keeps its module-level `//!` summary. Every public
type, every public enum variant, and every public function carries a `///` doc
comment restating its contract; a public struct field carries a `///` doc comment
only where its name alone does not convey the contract, and simply named fields may
carry none. The private helper functions and private constants of this module carry
no doc comment. Beyond the module summary and these public-item doc comments the code
carries no commentary of any kind. Use no em dashes anywhere in the generated code,
including inside string literals and doc comments.
