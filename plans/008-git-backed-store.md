# 008: The git-backed store

Status: designed, gated, not started. Informed end to end by the
2026-07-31 spike (scratchpad spike-git-store), whose measurements are
cited inline. Supersedes the tracked-packfile layout of plan-era
commits 6729dcf..ed36d55 when it lands; until then packfiles remain
the shipped design.

## Goal

A napl user's pull request shows zero store paths. The store still
clones with the repo, travels on every push, merges without human
judgment, and loses nothing the current design keeps. No new servers,
no per-clone configuration, no command a user must learn.

Non-goals: changing object identity, the envelope format, the commit
decision table, attribution, or any porcelain semantics. This is a
storage backend swap behind the existing store trait.

## Shape

The store's committed objects move out of the working tree and into
git's own object database, held together by one ordinary branch named
`napl-store`.

- Every committed napl object becomes a git blob whose bytes are the
  envelope verbatim. The napl name stays the SHA-256 of those bytes;
  git's oid is a second, never-user-visible name. Verified: 1000
  envelopes round-tripped bit-exact through git blobs, 0 mismatches.
- A two-level git tree mirrors today's fanout, `<name[..2]>` dirs of
  `<name[2..]>` entries, mode 100644.
- One git commit per napl store transaction, parent the previous
  store commit, so store history is a real, inspectable commit chain.
  The commit message is `napl-store: <snapshot-hash>` with trailers
  `Napl-Snapshot: <hash>` and `Napl-Contract: <version>`.
- napl HEAD is no longer a file: it is the snapshot trailer of the
  `napl-store` branch tip. Reading HEAD is one ref read.

## Determinism

Git commits carry author, committer, and timestamps; none may smuggle
ambient environment into store bytes. The commit signature is the
fixed identity `napl-store <store@napl>` and the fixed timestamp
epoch 0 +0000. Two workspaces performing the same transaction over the
same base produce byte-identical git commits. The 1970 dates in a
branch listing are cosmetic and honest: display metadata never enters
identity, exactly as the existing telemetry law. The spike found
gix's convenience `repo.commit()` stamps wall-clock time, so the
implementation must build the commit object explicitly; measured and
proven workable.

## Concurrency: the ref transaction replaces the HEAD lock

Today's hand-rolled compare-and-swap (HEAD file, lock file, dead-owner
steal) is replaced by a git ref transaction with expected-old-value:
move `refs/heads/napl-store` from exactly commit A to commit B or fail.
This is a strict simplification: the critical section disappears into
a primitive git has hardened for two decades. The napl-level decision
table is untouched; a lost ref race surfaces as the same head-moved
outcome the table already judges. Local coordination state that never
travels, staging records, INSTALLED, markers, attempt files, stays as
plain gitignored files under .napl exactly as today.

## What the store keeps forever

A store commit's tree holds the full object set at that moment;
structural sharing makes an unchanged fanout subtree free. Because
every historical tree stays reachable from the commit chain, git gc
can never prune a store object, and a napl-level sweep would require
rewriting branch history, which force-push protection forbids. The
git-backed store is therefore append-only by construction. This is
the four-blob scar made impossible, and it retires napl gc's sweep
role: gc keeps only its staging-litter cleanup and its dry report.
The packfile machinery (napl-store pack v1 format, index, repack
operation, auto-repack threshold) is deleted; git's own gc packs
better and anchors correctly, measured 6.1x compression, 1252 files
to 6.

## Travel

- Clone: branches fetch by default; a plain git clone arrives with
  the complete store. Measured over file:// and git:// transports.
  The hidden-ref alternative fails this exact test silently and is
  rejected permanently.
- Push: `napl init` installs a pre-push hook when
  .git/hooks/pre-push is absent (never overwriting an existing hook;
  when one exists, init prints the one line to add). The hook pushes
  `napl-store` before the user's push proceeds. Ordering carries the
  safety: code can never land without its records; a store push that
  lands without its code is harmless surplus, append-only content
  nothing references yet. The atomic dual push
  `git push --atomic origin <branch> napl-store` remains the belt for
  CI and scripts; the measured non-atomic split-brain (store moved,
  code rejected) is benign in this direction and impossible in the
  harmful direction.
- Merge: two writers can only disagree about ref position, never
  content, because identical objects get identical names on both
  sides, measured. Reconciliation is the union merge: read-tree of
  base and both tips with an isolated index, write-tree, commit with
  two parents, move the ref. Zero unmerged entries by construction,
  measured including the identical-add case. napl runs this
  automatically when it finds the remote-tracking ref diverged; no
  human ever resolves the store.
- Protection: the branch needs delete and force-push protection, the
  only measured way to lose objects. init teaches the two rules; on
  GitHub they are one branch-protection entry.

## Reading and writing

All in-process through gitoxide (gix). The subprocess route is dead
on measurement: 143 ms per object added versus 0.4 ms in-process and
12.6 ms for today's file write; 39x slower over 1000 objects. gix
also beats today's design outright: 1.5x faster bulk write, 3.7x
faster read, 0.038 ms per object.

- publish_object becomes write_blob plus a tree update, idempotent by
  content address; git's natural no-op replaces the tmp-then-
  no-replace-link dance. Integrity keeps the same law: read-back
  bytes re-hash to the expected napl name or the read is refused.
- object_bytes resolves through the branch tip's tree. Loose-vs-pack
  reading disappears as a concept.
- The store trait grows a GitProvider implementation beside
  DiskProvider and the in-memory provider, with the existing parity
  test extended three ways. DiskProvider remains the backend for
  gitless workspaces (tests, embedded uses); a workspace inside a git
  repository defaults to GitProvider after migration.

## The two laws this touches

1. No-process: preserved only via gix. Shelling out to git violates
   the law and the measurements independently condemn it. gix writes
   ordinary objects and loose refs; plain git reads them, fsck is
   clean, gc anchors correctly, all measured.
2. Dependency law: gix at default-features false is 153 crates and
   about 3.0 MB of binary. This is the price and it needs an explicit
   ruling from the owner before the arc starts. No alternative
   satisfies both this law and the no-process law; that tension is
   the decision.

Additionally the durability contract: the spike could not establish
whether gix fsyncs loose-object writes. Before the flip, either prove
it, configure it, or wrap writes with explicit fsync at the provider
boundary. The current spec's fsync ordering is law until amended.

## Migration

1. Land GitProvider behind a feature flag, default off. Parity
   battery green three ways.
2. One-shot converter: walk objects and any pack into blobs, tree,
   one commit; re-hash every blob to its napl name. Measured cost
   0.355 s per 1000 objects.
3. Flip the default for git workspaces. git rm the tracked store
   files. Keep the tracked-file reader one release for old checkouts.
4. init gains: branch creation, hook installation, protection
   teaching.

## Gates, in order

1. GitHub reality spike on a throwaway repository: atomic dual push
   acceptance, branch protection interaction, direct-push policy,
   shallow and blobless clone behavior of the store branch. One hour,
   requires owner approval because it touches real GitHub.
2. Owner ruling on the gix dependency.
3. gix fsync verification.
4. Org-policy answer for teams requiring PRs on every branch: where
   direct pushes are forbidden, the design fails and tracked
   packfiles remain the floor. Documented, not solved.

## Open questions carried from the spike

Shallow and partial clone completeness; growth at 100k store
commits; git archive and tarball consumers who lose the store by
construction; whether worktrees share the store branch cleanly.
