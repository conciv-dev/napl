# The NAPL store: a content-addressed provenance ledger replacing journal.jsonl

Date: 2026-07-25. Status: rev 5 (rev 4 plus maintainer rulings plus the r5 SOUND-WITH-FIXES fixes: hierarchical two-level occurrence contract, attribution intersection levels, an enforced bootstrap invariant, restored parallel-domain gate scenarios). Rev 3's review (transcript `journal-store-codex-r3.txt`) audited rev 2's findings as 12 of 14 resolved and narrowed to 5 issues, all in the install protocol's fine print; rev 4 closes them: an install stabilization loop with a durable installed stamp, the INSTALL lock as sole live-tree write authority, install-side durability ordering, an `outcome` field on gen events, and one publication primitive. Rev 1 was reviewed adversarially (codex gpt-5.6-sol, RETHINK, 20 findings) and against a study of Unison's implementation (`unison-research.md` in the session scratchpad; reference clone at `~/Public/web/unison-reference`). Rev 2 restructured around authority, transactions, targets, and honest migration; its review (RETHINK, transcript `journal-store-codex-r2.txt`) audited rev 1 as 9 resolved / 6 mostly / 4 partial / 1 unresolved and found 14 new issues, all in the parallel transaction protocol and the slice boundaries. Rev 3 resolves those: monotonic serialized installation, per-transaction markers, a normative durability order, module-level conflict domains covering all targets, planned-write-set domain discovery, copy-based staging with a hermetic Cargo environment, durable attempt markers, legacy query capabilities, and end-consolidated gates under the direct-rewrite execution model. Prompts-only feature: the deliverable is a bundle of .napl modules plus conformance scenarios; hand-written change is limited to existing glue seams.

## Problem

The journal is one global `journal.jsonl`: a flat append-only JSONL file with a global monotonic `gen` counter, whole-file read plus rewrite in `state_io`, and a byte-pinned corrupt-line-skip protocol. At review time the live ledger holds 231 entries, 149 of them with no file patches, and has been surgically edited twice. Accumulated pressures:

1. Reword needs a new mode plus verdict plus batchId, and any journal schema change today ripples through blame, exhaustive matches, and equivalence fixtures.
2. `reworded` status wants a provenance reducer over history; no consumer reads the journal that way today.
3. Machine-layer derivation flakes emptied a `.mapl` file with no trace: there is no derivation-outcome record.
4. `gen.lock` serializes all generation globally, partly because the journal is a single file wholly rewritten on append.
5. Corrupt-line skip semantics are byte-pinned tolerance for a fragile format.
6. Surgical revert means deleting a line from a shared file by hand. Fragile by design.
7. Forward goals: parallel and chunked gens, and structural diffs that render compact, precise LLM bundles instead of whole files.

## Prior art

- **git**: immutable content-addressed objects plus tiny mutable refs; parallel writers never conflict on objects; revert moves a ref. git's safety comes from machinery this design now specifies for itself: an index (our staging), an object publication protocol, ref locking, and explicit checkout boundaries (our install phase).
- **Unison**: definition identity is the hash of content; names are metadata; the codebase is append-only. Decisive evidence from the implementation study: **Unison's codebase format v1 was exactly this design's loose-content-addressed-files-under-git idea, and they abandoned it for SQLite (v2/v3) at language-ecosystem scale** (`docs/repoformats/v1-DRAFT.markdown` vs `v2.markdown` in the clone). NAPL's object count (dozens of modules, not every definition in an ecosystem) keeps loose files viable, and loose files buy the one property Unison cannot have: lock-free concurrent object writes (their single-writer SQLite still causes lock-contention work in 2024-2025). The condition: the derived-view layer must never full-scan the store, and a pack/SQLite escape hatch stays documented.
- **Prolly trees / Merkle Search Trees** (Dolt, Noms, atproto): content-addressed balanced trees with history-independent shape. Review evidence and the Unison identical-member hashing scar (issue #2787) both cut against using them for prompt bodies: prompts are small, and content-only leaf identity is ambiguous for duplicate blocks. Merkle trees are used only where they pay (generated directory trees); prompt bodies get the two-level occurrence index.

## Decisions

Maintainer decisions (2026-07-25):

1. **Scope: full parallel-gen architecture**, built as one direct rewrite (see Execution model).
2. **Leaf unit: prompt blocks** (semantic units), aligned with attribution; sentence precision from day one via the two-level block index (maintainer ruling below).
3. **Migration: clean break**, one-shot `napl migrate`, sanctioned golden rewrites, no dual-format tolerance.
4. **Store content: full content-addressed blobs**; patches are derived.
5. **Concurrency: CRDT object layer plus coordinated head**; per-module order is a semantic requirement, so heads are deliberately not a CRDT.

Design decisions from the review chain and research:

6. **Authority rule**: HEAD is the single source of truth once the rewrite lands. `map.json`, the workspace root manifest, derivation documents on disk, and the generated working tree are materialized views of HEAD.
7. **Target dimension is first-class in state, serialized in execution**: module-state carries per-target artifacts, events name their target, but one conflict domain covers a module and ALL of its targets, so a module's event chain stays single and linear. Parallelism is across modules, not across one module's targets (today's corpus has one target per module; cross-target parallelism for one module is explicitly out of scope).
8. **Prompt identity is byte identity**: the full prompt blob's hash is the staleness signal. Segmentation is an index over those bytes, versioned independently.
9. **Block occurrence identity is snapshot-local**: a block occurrence is (content hash, document index). Diff correspondence across versions is computed by content alignment, never by index equality.
10. **Two-level block index, Merkle generated trees**: prompt bodies use the two-level occurrence index (atoms plus sentence sub-spans, hierarchically aligned); generated file trees use git-style tree objects; the snapshot root map is flat at v1 scale with a documented tree-index escape hatch.
11. **Store-wide `hashFormatVersion`** baked into every object preimage.
12. **Global ordinals survive** as a stable API, allocated inside the commit critical section and stored in the committed event.
13. **Installation is monotonic and serialized**: an installer never materializes its own snapshot; it advances the live tree to the current HEAD under a global install lock. Stale installers cannot regress newer state, by construction.
14. **Objects are never shared into writable trees**: object files store envelope bytes and materialization always copies payloads out. No hardlinks into staging or the live tree.
15. **Direct rewrite**: no shadow store, no dual-write, no interim authority states (maintainer ruling; see Execution model). Legacy files stay authoritative only until the rewrite lands, then journal.jsonl retires in the same landing.

## Object model

Everything lives under `.napl/store/`. An object file's bytes are its full envelope: `"napl-store " || kind || " v" || hashFormatVersion || " " || payloadByteLength || "\n" || payload`, and the object's name is the hex SHA-256 of those envelope bytes (typed, versioned, length-prefixed; identical payloads under different kinds get different names; a stored object can never be linked directly into a source tree because it is not bare payload). `hashFormatVersion` starts at 1 and is store-wide. Layout: `objects/<first two hex>/<remaining hex>`, plain files, committed to git. `tmp/`, `locks/`, `markers/`, and `attempts/` are gitignored and ignored by traversal.

Payload rules: `blob` payloads are raw bytes, byte-for-byte, never re-encoded (generated files, prompt files, and authored YAML derivations keep their exact bytes). All other kinds serialize as canonical JSON: UTF-8, sorted keys, no insignificant whitespace, single line, trailing LF.

### blob

Raw content: a generated file, the complete prompt file bytes, an attribution document, an IR document, a mapl document, a task bundle, a diagnostic payload.

### block-index

The segmentation index for one prompt blob: `segVersion` plus a two-level ordered structure over the prompt bytes. Level one is the structural layer: frontmatter split per top-level field, body split on markdown block boundaries (paragraph, heading, list item, fenced code block), each an **atom record** `{atomIndex, contentHash, byteStart, byteEnd, lineStart, lineEnd}` where `contentHash` is the SHA-256 of the atom's exact bytes (an identification hash inside the index; atoms and sub-spans are not published as separate blob objects). Atom occurrence identity is `(contentHash, atomIndex)`. Level two gives sentence precision from day one: inside each prose paragraph and list item, **sub-span records** `{parentAtomIndex, subIndex, contentHash, byteStart, byteEnd, lineStart, lineEnd}`; `subIndex` is local to the parent atom, and sub-span occurrence identity is `(parentAtomIndex, subIndex, contentHash)`, so a sub-span is always anchored to its enclosing atom. Splitting uses a pinned deterministic rule set (terminator followed by whitespace and a sentence opener; protected spans are never split: backticked code, fenced blocks, version-number and path patterns, a pinned abbreviation list). The splitter is conservative by construction: any text it cannot split with certainty stays a single sub-span equal to its paragraph atom, so splitter ambiguity can only coarsen a bundle, never corrupt one. Headings and fenced blocks carry no sub-spans. The whole function is pure, no LLM, and conformance-pinned at both levels. Because the index carries byte and line spans against the stored prompt blob, prompt bytes reconstruct exactly and line-based attribution coordinates map to occurrences by pure span intersection; diff and bundles operate on sub-spans, falling back to the enclosing atom where a sub-span boundary is unavailable. A `segVersion` bump regenerates indexes from stored prompt blobs; prompt identity (the blob hash) is untouched, so nothing becomes stale and history stays comparable.

### tree

A git-style directory tree over generated files: sorted entries `{name, kind: file | dir, hash, mode}`. Used for generated output only.

### module-state

One module's authoritative state: `{promptBlob, blockIndex, mapl?, targets: {<target>: {generatedTree, attribution?, ir?}}}` (hashes; optional where a derivation has legitimately not run, with absence distinguished from `unknown` legacy gaps, see Migration). The prompt side is target-independent; artifacts are per target. Whether mapl and IR are per module or per target in current on-disk layout is verified at implementation-plan time by inspecting the derivation writers; the schema slot moves accordingly. `promptHash` as a concept is the `promptBlob` hash.

### event

One provenance step for one module (naming its target where the step is target-scoped). Fields: `parents` (prior event hashes for this module's single chain; the chain is linear because the module's conflict domain covers all its targets), `module`, `target?`, `kind`, `ordinal` (the global gen number, allocated at commit), `timestamp`, `engine`, `stateBefore?`, `stateAfter`, plus kind-specific payload:

- `gen`: mode (`full | incremental | force`), outcome (`ok | failed | interrupted`), attempt count, task-bundle blob hash. As with derivations, a non-`ok` outcome never advances authority: `stateAfter` equals `stateBefore`, and when `stateBefore` is absent (a failed first-ever gen of an unborn module) `stateAfter` is absent too; the non-advancing rule is "both equal or both absent". Any partial output is referenced as diagnostics.
- `reword`: judge verdict, batchId, bundle blob hash.
- `reconcile`: drift summary, amendment bundle hash.
- `move`: the location heal context. A move writes no new blobs, only a new module-state whose tree paths changed.
- `derivation`: which derivation, outcome (`ok | retried | failed | interrupted`), attempt count, error text, diagnostic blob hash on failure. **A failed or interrupted outcome never advances authority: `stateAfter` equals `stateBefore`; failed output is referenced as a diagnostic blob, not installed as state.** `interrupted` events are written by recovery from durable attempt markers (see Transactions), so a writer that dies mid-derivation still leaves a queryable record.
- `audit`: expected-no-op assertion result.
- `revert`: what was reverted and why (see Reverts).
- `legacy`: a migrated journal.jsonl entry, carrying the original JSONL line verbatim as a blob reference plus its reconstruction classification. Legacy events are a declared-partial type: `stateBefore` and `stateAfter` may reference the distinguished `unknown` state sentinel, and reducer queries answer over them per the capability rules below. No state is synthesized to satisfy the modern shape.

New kinds are additive; nothing existing changes shape.

### snapshot

A commit: `parents` (one, or two at a merge), `seq` (equal to the committed ordinal), and the root map: module name to `{moduleState, eventHead}`, canonically sorted. The genesis snapshot carries exactly one parent, the **genesis sentinel**: the all-zeros object name (sixty-four `0` characters), pinned here as a store-wide constant (maintainer pin, 2026-07-26). It is shape-valid, never published, and by construction absent from every store, so the spine walk's absent-ancestor rule terminates at it with no special genesis case in any reader. Both `napl migrate` (writing the migrated ledger's final snapshot chain root) and a fresh store's first commit use this same sentinel; no other snapshot may reference it. The pin binds PRODUCERS of genesis snapshots; test fixtures exercising absent-ancestor behavior may use any absent hash (the store_io corpus uses sixty-four nines) without violating this pin (maintainer clarification, 2026-07-26). The history spine (parents, seq, ordinal) is readable from the snapshot object alone, without loading module-states or events, so LCA, blame walks, and `--gen` lookups never deserialize bodies. At v1 scale (about 65 modules) the root map is flat; the documented escape hatch is a sorted tree index over the map under a `hashFormatVersion` bump.

### refs

`HEAD`: one line, the current snapshot hash. The only mutable file in the store.

## Authority and materialized views

Once the rewrite lands, HEAD is authoritative. Every path the toolchain touches is classified into exactly one of three classes, and each class has its own write rule:

- **Domain-owned paths**: a module's generated crate files and its per-module derivation documents. Ownership governs staging and commit: only the holder of the module's domain lock may stage, commit, or revalidate writes for these paths. Live-tree writes are a different authority entirely: **every write to the live tree, domain-owned or snapshot-wide, is performed only by the holder of the `INSTALL` lock**, which materializes committed snapshots. A domain-lock holder never writes the live tree directly.
- **Snapshot-wide derived views**: `map.json` (a cache stamped with the snapshot hash it was built from), the workspace root manifest, and any future whole-workspace artifact. Written only under the global install lock, only by the monotonic installer (below). Readers that find a stale or missing cache rebuild it **in memory only**; read-side code never repairs caches on disk. On-disk repair is exclusively the installer's job, and the installer re-reads HEAD immediately before each atomic replacement, so it can never write a view older than what is installed.
- **Build-local ephemera**: staging `Cargo.lock`, `target/` directories, temp files. Never authoritative, never enter the store, never installed.

This classification is itself conformance-pinned: a scenario asserts that every path the gen pipeline writes falls into exactly one class.

## Transactions

The rev 1 claim that interrupted writers leave only unreferenced objects was false for the real generator, which mutates the live tree during a gen. Rev 3 stages everything and installs monotonically. This converges deliberately with the AST-docs gen-commit design and the tests-removal durable transaction: one primitive, three consumers.

### Locks

One primitive for all locks (`locks/<name>.lock`): exclusive atomic creation (`O_CREAT|O_EXCL`), payload = random owner token, pid, process start time, and the lock's purpose fields; a lock file that fails to parse is treated as held-and-stale-eligible, never trusted. Release checks ownership by token. Stale policy: a lock whose pid is dead (pid plus start-time match, same host only) may be stolen by atomically renaming it aside; a live pid is never stolen; stealing itself happens under the janitor's own lock so two recoverers cannot race. Lock keys are hash-encoded; module and target names never form filesystem paths. No multi-machine claims in v1.

Three locks exist: per-domain locks (one per module, covering all its targets), the `HEAD` lock (commit critical section), and the `INSTALL` lock (live-tree materialization).

### Conflict domains

A domain is a module plus the complete **planned write set** of a gen for it: the output crate directory (or directories, for grouped crates) and its per-module derivation documents, computed by a deterministic function of (module, target layout rules, proposed output paths). The function is total: it works for modules that do not exist in HEAD yet, because it derives from layout rules and the frontmatter, not from the snapshot root. Two planned write sets that intersect on any domain-owned path map to the same domain (grouped crates share one domain). At commit time, under the HEAD lock, the planned write set is revalidated against the actual staged output; a write outside the declared domain aborts the transaction loudly. Snapshot-wide views are not part of any domain; they are serialized by the install lock, so their overlap across transactions is expected and safe, not a modeling bug. After revalidation, an overlap between two different domains' owned paths is a modeling bug and is reported loudly.

### A gen transaction

1. **Acquire the domain lock** for the module.
2. **Stage.** Read HEAD (snapshot S0). Build an isolated staging workspace under `tmp/<owner token>/` by **copying** payload bytes out of store objects (never hardlinks; objects are envelope files and are never shared into writable trees): the module's crate, the complete transitive path-dependency closure, and a staging manifest that is a deterministic projection of the workspace manifest (workspace-inherited fields resolved, resolver and profile settings carried, members restricted to the staged closure). `CARGO_TARGET_DIR` points into the staging directory; the staging `Cargo.lock` is seeded from the live tree's when present, else generated fresh; both are build-local ephemera. The agent runs here; `cargo test` runs here; a staged test must mean exactly what the live-tree test would mean, and conformance covers path-dep resolution and workspace inheritance to hold that. The live tree is untouched through this entire phase.
3. **Attempt markers for fallible steps.** One marker per writer, `attempts/<owner token>.json`: before each fallible step (the agent run, each derivation) the marker is atomically replaced (temp write, fsync, rename) with the current operation: attempt id, operation, module, target, phase, diagnostic references so far. Immediately after each fallible step completes, the marker is atomically replaced again with a completed record for that step, before any other work, so the marker never names a finished operation as in-flight and a crash in the gap between steps cannot fabricate an interruption. On clean completion of the transaction the marker is deleted. If the writer dies, the janitor finds the dead-owner marker and, through a normal commit, records a `gen` or `derivation` event with outcome `interrupted` for an in-flight record (a completed record yields no event) referencing whatever diagnostics were captured. Marker-to-event recovery is idempotent: before converting, the janitor checks whether an event carrying that attempt id already exists, so a crash between the event's commit and the marker's deletion cannot produce duplicates. This is what makes crashed attempts queryable rather than anonymous litter.
4. **Publish objects.** One publication primitive, used everywhere: write to a uniquely named file in `tmp/`, fsync the file, hash, verify, create the fan-out directory if needed, then **no-replace link** (`link(2)`, which fails with `EEXIST` rather than replacing) into `objects/`; on `EEXIST`, verify the existing object's bytes against the expected hash (match: publication already happened, done; mismatch: loud integrity error); fsync the object directory; unlink the temp name. Crash here leaves verified-or-invisible objects only.
5. **Commit (the HEAD critical section).** Everything ordinal-independent is precomputed and published before this point; the critical section contains exactly: acquire `HEAD` lock; re-read HEAD (S1); if S1 differs from S0, diff root maps and rebase if our domain is untouched (rebuild the candidate snapshot on S1; our module's event chain has provably not moved, because our domain lock covers the module and all its targets), else abort loudly; revalidate the planned write set; allocate `ordinal` = S1.seq + 1; finalize, publish, and fsync the event and snapshot objects; write the **per-transaction marker** `markers/<snapshot hash>.json` (owner token, snapshot hash, domain, ordered install steps), fsync file then directory; write HEAD's temp file, fsync it, rename over HEAD, fsync the store directory; release the `HEAD` lock. The normative durability order is exactly: object temp write, object file fsync, object no-replace link, object directory fsync (per object); marker temp write, marker file fsync, marker rename, marker directory fsync; HEAD temp write, HEAD temp fsync, HEAD rename, HEAD directory fsync. The critical section's latency is dominated by a handful of small-object fsyncs; the end gates include measuring it on the real corpus and pinning a budget.
6. **Install (monotonic, stabilized).** Acquire the `INSTALL` lock; it is the sole authority for every live-tree write. The live tree carries one durable **installed stamp** (`INSTALLED`: the snapshot hash the tree was last fully materialized to; a snapshot-wide view by classification, mutated only here). The loop:
   1. Read HEAD; capture it as the target snapshot S.
   2. Materialize S consistently and completely: for every module whose state differs between the stamped snapshot and S, install domain-owned paths; then snapshot-wide views (map.json cache stamped S, root manifest for S); then permissions; delete obsolete files listed by tree diff. Every file install is copy-payload-to-same-directory-temp, fsync, atomic rename; deletions, renames, and newly created directory entries are followed by their parent-directory fsyncs; permission changes are followed by an fsync of the affected file. All of this precedes the stamp, so the stamp never certifies non-durable contents or modes. All steps are idempotent.
   3. Only after every step of S is durable, write the `INSTALLED` stamp = S (temp, fsync, rename, directory fsync). The stamp is written last, so a stamp never certifies files that are not durably in place, and recovery reinstalls exactly the diff between `INSTALLED` and HEAD.
   4. Re-read HEAD. If it moved past S, loop to the new HEAD. If not, exit the loop.
   5. Delete every marker whose snapshot is an ancestor of (or equal to) `INSTALLED`, fsync the marker directory.

   Release `INSTALL`, then the domain lock. The loop guarantees the live tree is never a mix of two snapshots at rest: mid-install states exist only while `INSTALL` is held and are certified by the stamp only when complete; observers (status, LSP) compare `INSTALLED` to HEAD and report install-in-progress or interrupted rather than trusting mixed contents. A slow installer can never regress newer work: stale in this protocol means the loop runs one more iteration.

### Markers and recovery

Markers are immutable and per-transaction, keyed by snapshot hash; they are never overwritten. A marker may exist before its HEAD rename (the deliberate pre-HEAD window). Recovery rules, all executed under the `INSTALL` lock:

- A marker whose snapshot equals HEAD or is an ancestor of HEAD: the commit succeeded; run the monotonic installer to current HEAD, then delete the marker (and any other ancestor markers).
- A marker whose snapshot is neither HEAD nor an ancestor: if its owner lock is live, leave it alone (the pre-HEAD window belongs to a running writer); if the owner is dead, the commit never landed: delete the marker and let the janitor collect its objects.
- Recovery is idempotent and may itself crash at any point: every action is either an idempotent install step or an atomic delete, so rerunning recovery converges.

Every command checks markers at startup and runs recovery when any are actionable. `napl status` reports an `interrupted` class while an actionable marker or dead-owner attempt marker exists.

### Crash matrix

| Crash window | Live tree | HEAD | Recovery |
|---|---|---|---|
| During stage, attempt, or publish | untouched | unchanged | janitor: dead attempt marker becomes an `interrupted` event; staging dir and unreferenced objects collected |
| After marker rename, before marker directory fsync | untouched | unchanged | marker may or may not survive; either way HEAD did not move: dead-owner marker deleted, janitor collects |
| After marker durable, before HEAD temp fsync or rename | untouched | unchanged | dead-owner non-ancestor marker deleted; objects collected |
| After HEAD rename, before HEAD directory fsync | possibly stale | new (may need directory recovery on some filesystems) | marker is ancestor-or-equal: roll forward via monotonic install; the marker's survival is guaranteed because its fsync ordering precedes HEAD's |
| During install, before stamp write | partially materialized, stamp names the prior snapshot | new | `INSTALL` recovery: reinstall the diff between `INSTALLED` and HEAD (idempotent); a stamp never certifies non-durable files because it is written last |
| After stamp write, before marker delete | consistent | new | ancestor-marker delete is a no-op-safe cleanup |
| During recovery itself | any of the above | any | recovery is idempotent; rerun converges |

The janitor (`napl store clean`, also run opportunistically): under its own lock, delete `tmp/` entries, dead attempt markers (after recording their `interrupted` events), dead non-ancestor commit markers, and unreferenced objects owned by dead writers. Full GC stays future work; when built it is Unison-style copy-reachable-to-a-fresh-directory and atomic swap, likely preceded by a `squash` command.

The global gen.lock survives until the parallel-execution phase of the rewrite, where per-domain locks plus this protocol replace it.

## The end goal: whole-changeset compilation (maintainer, 2026-07-25)

The user-facing point of all of this: edit any number of prompts across any number of modules, then compile the whole change in one operation. No more one-module-at-a-time serial gens. `napl gen` with no arguments becomes the changeset compiler:

1. **Stale-set discovery**: structural diff of the working tree's prompt blobs against HEAD module-states. O(changed), no scanning of content that did not move.
2. **Batch planning**: a pure planner orders the stale set by the `deps:` graph (dependents after dependencies) and groups it into concurrent **waves**: modules in the same wave have disjoint conflict domains and no dependency edge between them.
3. **Wave execution**: every module in a wave runs its gen transaction concurrently (the Phase D machinery: per-domain locks, CAS with disjoint rebase, monotonic install). Waves run in sequence; a failed module halts its dependents but not unrelated chains, and the report says exactly what ran, what passed, what halted and why.
4. **Changeset identity**: all events of one sweep share a `batchId` (the field reword already carries becomes universal on `gen` events), so provenance, blame, and the site can render "this changeset" as one unit.
5. **One report**: a single per-module verdict table for the whole changeset, the same shape reword's batch UX defined.

This is the acceptance bar for the rewrite as a whole: the em-dash pass that took a multi-agent day of serial gens should be expressible as "edit 50 prompts, run `napl gen`, read one report".

## Reverts

A revert is a new forward snapshot: the selected module's entry points to an earlier module-state, every other module keeps its HEAD state, and a `revert` event records what was reverted and why. Moving HEAD backward is not a revert and exists only as an explicit destructive `napl store reset`, if ever. This replaces surgical line removal with an honest, append-only operation.

## Derived views: typed reducer queries

`store_reduce` is a rebuildable cache layer keyed by HEAD, never authority, and never full-scans the store (it walks spines: snapshot parents and event chains). It exposes typed queries, not one universal fold. Every query declares its **legacy capability**: over `legacy` events with `unknown` states it returns an exact result, an explicitly partial result (marked as such in the payload), or a typed unsupported-for-legacy error; it never fabricates state. The binding consumer matrix; the implementation plan verifies completeness by grepping every prompt that touches journal, map, or prompts-at-gen state (16 prompts at review time), plus initialization, healing, and watch/LSP startup paths:

| Consumer | Query | Error policy | Legacy capability |
|---|---|---|---|
| `statusclass` / `statusclass_io`, `cmd_status_io` | `classify(module, target)`: clean, never-generated, prompt-stale, drifted, unattributed, reworded, interrupted, moved | corrupt store is a hard error; missing view cache rebuilds in memory | exact (classification depends on HEAD state, which migration seeds fully) |
| `lsp_classify` / `lsp_state_io` | same classification | fail-soft: LSP degrades to no-diagnostics on store errors, never writes state | exact |
| `blame`, `blame_render`, `cmd_blame_io` | `fileHistory(path)` incl. renames and deletions via tree diffs; `eventByOrdinal(n)`; `promptDiffOf(event)` | pinned CLI output preserved via sanctioned goldens | partial: patch and prompt-diff render from legacy payload verbatim; state materialization unsupported where `unknown` |
| `cmd_gen_io`, `incremental`, `gen_prompt_diff` | `promptBytesAtHead(module)` (replaces prompts-at-gen, byte-exact), `bundleSince(module, stateRef)` | absence of a baseline means full mode, as today | exact at head; `bundleSince` unsupported across `unknown` states (falls back to full mode) |
| `reconcile_derive`, `cmd_reconcile_io` | `driftBaseline(module, target)`: exact blobs to diff against, no patch replay | verification failure is loud | exact (head-anchored) |
| `driftdetect_replay`, healing | `treeAt(module, target)`, `moveRecords(module)` | ambiguity refuses, as today | exact at head; historical `treeAt` partial |
| site fixture builder, `@napl-lang/wasm` `blameReplay` / `driftDetect` | `eventGraph(module)`: events with materialized states where available | fixtures rebuilt with the migration | partial: legacy nodes carry payload and classification instead of materialized states |
| `napl audit`, reword | `bundleSince`, `rewordChain(module)` | judge-facing, fail-closed | exact (post-migration events only) |

`next_gen_number` disappears as an API; ordinal allocation lives inside the commit critical section.

## The diff engine is the LLM bundle

`store_diff` structurally diffs two module-states (or snapshots, walking only changed root-map entries). For prompts, correspondence is **hierarchical**: first align atoms (longest-common-subsequence over the atom `contentHash` sequences, duplicate ties broken deterministically by nearest index), then align sub-spans only within pairs of corresponding prose atoms (LCS over sub-span content hashes, same tie-break); when either side of an atom pair lacks reliable sub-spans (a protected or unsplittable atom), that pair is compared at the atom level. Unmatched atoms are wholly added or removed; their sub-spans are never cross-matched into other atoms. Old and new indices are reported separately at both levels; occurrence identity is snapshot-local and index equality is never used for cross-version matching, so an insertion near the top does not churn the suffix and a paragraph that splits differently between versions degrades to atom-level comparison for that pair. Changed occurrences map to attribution slices by span intersection against the line-based attribution document, resolved against the block-index version attribution was recorded under. Intersection is attempted at the sub-span level and holds only where the line coordinates uniquely select sub-spans; when a line range intersects several sibling sentences (attribution is line-based and multiple sentences can share a line), ownership deliberately coarsens to the enclosing atom rather than guessing a sentence split of the ownership. Partial-line intersections follow the same rule. Conformance pins the two-sentences-on-one-line case. The bundle: per module, changed blocks (before and after text, old and new occurrence identity, line spans) with their owned generated regions; old ownership, new ownership, and unowned changes labeled distinctly. Consumers: incremental gen task rendering, the reword judge, and audit (expected-no-op asserts an empty code-side bundle). Every bundle sent to an agent is stored as a blob and referenced by the event.

## Migration: audit first, lossy by declaration

Full historical reconstruction is impossible and this design does not claim it: prompts-at-gen holds only latest prompts, derivation directories hold only current documents, 149 of 231 entries carry no file patches, two entries were surgically removed, and one mapl was emptied by a flake with no durable record.

**Phase 1, `napl migrate --audit` (read-only, built first in the rewrite)**: classify every path chain as exact, missing-prefix, inconsistent-before, inconsistent-after, or unreconstructable, verifying both `hashBefore` and `hashAfter` at every step, handling moves, deletions, multi-entry paths, and formerly-skipped corrupt lines. Output is a migration report listing every anomaly. The two known scars are expected findings with pinned dispositions: surgical removals surface as missing-prefix (accepted, documented), the emptied mapl surfaces as a current-state-only module (no fabricated historical failure event).

**Phase 2, `napl migrate`** (refuses on dirty tree, aborts on any classification worse than the sanctioned report): every journal line becomes a `legacy` event carrying the original line as a verbatim blob. Where the chain verified exactly, reconstructed generated blobs are stored; elsewhere the event records the classification and stores nothing fabricated; unavailable states reference the `unknown` sentinel. The final snapshot's module-states are seeded from current working files (verified against current map.json hashes), so HEAD is complete and exact even where history is not. **Migration machinery is disposable (maintainer ruling, 2026-07-25): the language is v0 with no external users, so `napl migrate` and `napl migrate --audit` exist for exactly one run, ours.** After the end gates pass, a cleanup commit removes the migrate commands, their modules, and their conformance scenarios (a tag before removal keeps them single-revert recoverable, the ts-final/rust-final pattern), and deletes `journal.jsonl.migrated` (git history is the archive). What remains permanently: the `legacy` event kind and its read support in the reducer, because our own migrated ledger carries legacy events forever. The migration gate is CLI-output parity: derived views over the migrated store reproduce current CLI outputs byte-for-byte on the conformance corpus (modulo sanctioned goldens); reducer queries beyond CLI surface are gated per their declared legacy capability, not blanket parity.

## Conformance and storage measurements

A single gen writes roughly 10 to 20 objects; migrating the 231-entry ledger is estimated in the low thousands of objects. The rewrite includes a measurement task on the live ledger before goldens are authored, plus the commit-critical-section latency measurement. Conformance pins a deterministic store export (a sorted manifest of hash, kind, size, plus selected object payloads) rather than every loose file; dedicated raw-layout scenarios pin the envelope format, publication protocol effects, marker semantics, and HEAD durability order. Scenario families: object round-trip and envelope pinning, HEAD CAS conflict with disjoint rebase, domain revalidation abort, integrity failure on corruption, interrupted-install roll-forward, installed-stamp-written-last durability, install stabilization loop when HEAD advances mid-install, marker-ancestor cleanup, pre-HEAD-window marker preservation, monotonic install under two committed markers, interrupted gen and derivation outcome events, staged-dependency mutation cannot reach the store, hermetic staging (path deps, workspace inheritance, target dir isolation), attempt-marker to interrupted-event recovery, migration audit classifications, migration abort, legacy capability answers (exact, partial, unsupported), revert snapshots, derivation-failure events, reword events, block segmentation stability, segVersion rebuild, occurrence alignment under insertion, hierarchical alignment when a paragraph splits differently between versions, attribution coarsening for two sentences on one line, grouped-crate domain collision, new-module (unborn crate) domain discovery, ordinal allocation under contention. The two-lane concurrent end gate must force overlapping commit and install timing (synchronized barriers in the harness), not merely run two commands that may serialize by accident.

## What this kills and what it keeps

Kills: journal.jsonl and its schema, the corrupt-line warning contract, whole-file state rewrites, patch-chain replay, surgical revert, prompts-at-gen as a directory (replaced by `promptBytesAtHead`, byte-exact), and the global gen.lock (parallel-execution phase).

Keeps: the gen ordinal vocabulary (stable API, allocated at commit), `promptHash` semantics (now the prompt blob hash), line-based attribution as authored today (block occurrences map onto it; no attribution format change in this rewrite), the agent adapter seam, expected-no-op discipline (asserted by bundle emptiness), and map.json as a file on disk (demoted to a stamped derived cache when the rewrite lands).

## Unison lessons applied (steal / avoid ledger)

Stolen: append-only object store with rebuildable derived indexes; value-identity vs history-identity split (module-state vs event or snapshot, kept crisp: no timestamps or engines inside module-state, or dedup dies); body-free history spine; `hashFormatVersion` in every preimage; occurrence identity breaking duplicate-content ties; renames and moves writing zero blobs; explicit reviewable cascades (event kinds encode human-vs-mechanical at write time, structurally avoiding their synhash reconstruction and its rename bug); persisted-scratch-on-failure (attempt markers and commit markers); copy-reachable GC and squash as future pressure valves; validate-on-receipt sharing the read verifier when sync ever lands, with negotiation caps from day one.

Avoided: loose files at ecosystem scale (ours is module scale, with the pack/SQLite escape hatch documented); single-writer global storage locks; global interning tables; speculative metadata object kinds built before a consumer exists; prolly trees where a flat vector suffices.

## Execution model (maintainer ruling, 2026-07-25: direct rewrite)

No shadow period, no dual-write, no interim authority states. This follows the repo's clean-room precedent (the TS to Rust rewrite: intermediate green explicitly waived, the corpus the sole gate at the end). Things may break along the way and get fixed along the way; the finish line is everything green.

Build order (ordering only, not staged authority):

1. **Store core**: objects, envelope, publication protocol, HEAD with lock-based CAS, the reducer with its full query matrix, `migrate --audit` then `napl migrate`.
2. **Transactions**: staging workspaces, attempt and commit markers, monotonic serialized install, path classification, map.json and manifest as stamped views, `interrupted` status class, journal.jsonl retired.
3. **Block index and bundles**: two-level segmentation, occurrence alignment, `store_diff`, bundle rendering into incremental gen tasks; reword and audit build on this.
4. **Parallel execution and the changeset compiler**: conflict domains live, per-domain locks, global gen.lock removed, and the batch planner plus wave driver land, making no-argument `napl gen` compile the whole edited changeset in one operation (see The end goal).

Bootstrap invariant (self-hosting reality; the one enforced rule while everything else may break): the current shipping binary is what generates the new store modules, so the generator must have a protected path until the reseamed binary can take over. Enforcement, not declaration:

- Before the rewrite begins, a pinned copy of the current shipping binary is preserved at an independent path outside the cargo workspace and verified runnable; it is re-verified before every generation batch until the handover checkpoint.
- Until every new store module has been generated, no command seam is swapped and the pinned binary's legacy state inputs (journal.jsonl, map.json, prompts-at-gen) are not migrated, moved, or reformatted.
- The authority seam swap and `napl migrate` run only after a reseamed candidate binary passes a bootstrap smoke: generating one disposable scratch module end to end.
- If a reseam step breaks the candidate, the pinned binary remains the generator of record and the step is reverted; intermediate product behavior may stay red, the generator may not.

End gates, all consolidated at the finish: full conformance corpus green from the reseamed binary (goldens sanctioned-rewritten), migration audit report sanctioned and `napl migrate` verified on the live ledger with CLI-output parity, crash-matrix scenarios, kill-at-every-window tests, bundle equivalence (expected-no-op asserted by empty bundles matches today's behavior), a two-lane concurrent gen run, and the whole-changeset compile scenario (multiple edited prompts across dependency levels, one no-argument `napl gen`, one batchId, one report). Reword implementation follows the rewrite.

## Maintainer rulings (2026-07-25, closing the open questions)

1. **Execution: direct rewrite, no shadow** (supersedes the earlier one-campaign-shadow ruling from the same day). "Let's just get this working, stuff will break along the way, but they will be fixed." All gates consolidate at the end; see Execution model.
2. **Block granularity**: sentence precision from day one, no deferred-quality tiers ("this is the complete redesign"). Implemented as the two-level index above: paragraph atoms structurally, sentence sub-spans within them, conservative splitter that degrades to the paragraph atom rather than guessing. `segVersion` remains as format-versioning discipline, not a deferred-quality lever.
3. **Site replay fixture builder**: repointed at `eventGraph` with the migration, since journal.jsonl retires with the rewrite; legacy nodes carry payloads the builder can render.
4. **Migration machinery is disposable**: removed in a tagged cleanup commit after the end gates pass; only legacy-event read support survives. See Migration.
