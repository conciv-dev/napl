1. **[BLOCKER] P2’s conflict axiom is internally false and would serialize unrelated work.**

   > “Two operations conflict if and only if their closures intersect.”

   A closure includes shared read-only facts such as the contract version and dependency public surfaces. Therefore nearly every pair of closures intersects. Two sibling modules that read the same dependency would conflict under P2 even when they write disjoint outputs. This contradicts:

   > “Concurrent applies to modules with disjoint closures both land”

   and the claim that dependency-internal changes do not invalidate dependents. Intersection also cannot distinguish read/read overlap, which is safe, from write/write or stale-read/write overlap, which may not be.

   **Concrete fix:** Replace closure intersection with explicit read and write footprints. Conflict when write sets overlap, or when an accepted write changes a content identity in the arriving transition’s read set. Define “disjoint changes” in those terms. Shared contract versions and unchanged dependency surfaces must not cause conflicts.

2. **[BLOCKER] `inputKey` omits the generated-output base even though candidates are derived from it.**

   > “`inputKey`, per module: `H(canonical closure manifest)` over the module’s normalized source hash, dep public-surface hashes, placement constraints, and `contractVersion`”

   But the artifact also contains:

   > “existing owned outputs with base hashes”

   A generation may incrementally edit those outputs. If another commit changes the same module’s outputs without changing its source, dependency surfaces, placement, or contract version, the old `inputKey` still reproduces. The stale candidate can then overwrite newer generated work.

   The table’s fallback does not close this hole:

   > “competing commit holds the same module”

   A lock is transient. Once the competing commit releases it, the old receipt still has the same listed `inputKey`.

   **Concrete fix:** Include the expected module-state hash or complete owned-output base tree hash in the commit precondition. If this is intentionally separate from `inputKey`, define a distinct `baseStateKey` and require it to reproduce before applying candidate patches. Same-module state movement must be stale or conflicting even when source inputs are unchanged.

3. **[BLOCKER] “Closure reproduces” is not defined strongly enough to make rebasing semantics-preserving.**

   > “yes (disjoint changes) | rebase transition onto new head, install”

   > “application fails on base mismatch (subject to the closure rebase rule) rather than recalculating a different transition”

   Rebasing necessarily changes the transition’s parent snapshot, ordinal, resulting snapshot hash, and potentially ancestry patches. It may also change shared generated infrastructure. The current repository does exactly this for Rust targets: generation rewrites shared workspace and crate files, including the generated workspace `Cargo.toml` and shared-crate `Cargo.toml`/`src/lib.rs`. Those resources are not naturally owned by only one module.

   The current `commit_event` loop is narrower than the plan implies: it permits rebase only if the target module’s `RootEntry` still equals its original value, then rebuilds the event and snapshot against the new head. It does not prove arbitrary closure-scoped transition composition.

   **Concrete fix:** Define a pure `rebase(baseTransition, newHead)` operation and its proof obligations:

   - Every read identity and expected owned-output base still matches.
   - Candidate blobs remain unchanged.
   - Write/delete/move sets do not overlap intervening writes.
   - Shared aggregate files are either independently derived from the merged head or represented as separately owned resources.
   - Derived ownership, ancestry, and workspace-wide structural invariants are recomputed.
   - The rebased transition receives a new transition identity while retaining a link to the original receipt and candidate tree.

4. **[HIGH] The rev-1 total-mapping blocker is only partially fixed.**

   Rev 2 correctly demotes model-authored semantic attribution:

   > “Reported semantics (validated, labeled, never enforced).”

   and narrows the derived guarantee to:

   > “Every output byte belongs to exactly one module, target, transition, and source revision.”

   That fixes the contradiction if the enforced property is called ownership. However, the document continues to make derived prompt-region claims:

   > “No output is unattributed at file and patch granularity”

   > “Dead mappings (derived): generated lines whose attributed prompt region no longer exists”

   Derived patch ancestry can establish which transition introduced or preserved a line. It cannot establish which prompt region caused a newly generated line unless a deterministic prompt-region assignment algorithm exists. None is specified, and reported semantic claims explicitly cannot supply it.

   **Concrete fix:** State that total enforcement covers module/source-revision/transition ownership, not prompt-region semantics. Either remove “dead mappings” at prompt-region granularity or specify a deterministic structural partition that assigns every output span to a source region without relying on model claims. Label that partition structural, not semantic.

5. **[HIGH] Public-surface hashes are load-bearing but have no implementable definition.**

   > “A dependency changing only its internals does not touch a dependent’s closure”

   > “resolved direct and transitive dependencies with public surfaces and hashes”

   The language is forbidden from executing the target toolchain. In this repository, accurately identifying Rust public surfaces can require macro expansion, feature resolution, re-exports, and type resolution. The dead-surface section itself acknowledges that syntactic scanning cannot see macro expansion and glob re-exports. Therefore a compiler-independent public-surface hash cannot safely be inferred from arbitrary generated Rust.

   Transitive behavior is also unclear. A direct dependency’s syntactically unchanged API can expose types or guarantees from a transitive dependency whose surface changed.

   **Concrete fix:** Define public surfaces as a NAPL-owned, language-level contract/IR emitted deterministically from source and placement declarations, not inferred from generated target code. Specify whether a module surface hash commits to referenced transitive surface hashes. If the system only promises API-shape compatibility rather than semantic equivalence, say so explicitly.

6. **[HIGH] Whole-artifact `artifactHash` and per-module receipts do not have a reproducible scope.**

   The rev-1 byte-identity blocker itself is fixed:

   > “`artifactHash = H(... canonical artifact bytes ...)`”

   > “Verification reconstructs the full canonical artifact and compares bytes”

   However:

   > “`--module` slices it”

   and receipts contain:

   > “the artifactHash and per-module inputKeys”

   A whole-workspace compile and `--module A` compile will have different canonical artifact bytes even if module A’s semantic content agrees. The receipt does not specify whether its `artifactHash` addresses a whole compile, a sliced presentation, which module selection was used, or which changed-graph frontier was included. Verification cannot know which exact artifact to reconstruct.

   **Concrete fix:** Put a canonical artifact scope into the hashed artifact and receipt: target, selected modules, graph frontier, compile options, and ordering. Prefer a per-module artifact hash plus an optional whole-compilation manifest hash. Verification should reconstruct exactly the addressed object, not infer scope from the candidate manifest.

7. **[HIGH] Shared placement resources violate module-local closure and ownership assumptions in the actual repository.**

   > “A module’s closure is its own normalized source, its declared dependencies’ public surfaces, its placement constraints, and the contract version”

   > “Every output byte belongs to exactly one module”

   The generated Rust layout contains shared resources derived from multiple modules:

   - `src/.napl/src/rust/Cargo.toml` lists all generated crates.
   - Shared-crate `src/lib.rs` files list multiple generated modules.
   - Shared-crate manifests aggregate path dependencies from multiple modules.

   A commit for one module can therefore change bytes semantically dependent on other modules and placement state. Those bytes cannot truthfully belong exclusively to the committing module, and unrelated commits can race while rewriting the same aggregate files.

   **Concrete fix:** Model shared aggregates as first-class derived resources with their own ownership keys and closure manifests. Module commits should publish module-local state, then deterministically derive shared manifests from the merged snapshot under a shared-resource CAS. Add concurrent tests for two modules entering the same crate and two modules changing the workspace member set.

8. **[MEDIUM] Rule 7 undermines the claimed pure-read contract and lacks cache-integrity requirements.**

   > “Reads do not write, with one declared exemption: a read may maintain a disposable derivation cache”

   Elsewhere the plan says:

   > “Compiling never blocks anything: it is a pure read.”

   > “LSP, blame, cost, status provably mutation-free.”

   A cache-writing compile is not a filesystem read and can block, fail on read-only workspaces, race with other processes, leave partial entries, or consume unbounded disk. Byte-equality between warm and cold runs does not prove that corrupted or malicious cache entries are rejected.

   **Concrete fix:** Separate semantic purity from filesystem effects. Require compile and all query surfaces to succeed identically with caching disabled and on a read-only workspace. Specify content-addressed cache keys, object verification before use, atomic publication, corruption fallback, concurrency behavior, size/GC policy, and which commands may populate the cache. LSP/status should default to non-writing access unless explicitly configured.

9. **[MEDIUM] The same-module conflict/retry semantics are contradictory and not “complete.”**

   > “Same-module concurrent applies collide loudly; second writer loses and retries against the new base.”

   > “loud conflict, bounded retry against new base”

   > “The concurrency table above is the complete rejection semantics.”

   > “stale, regenerate” and “conflict, retry” outcomes exist

   It is unclear whether `napl commit` retries internally, returns a conflict for the harness to retry, or can safely reuse the same candidate after retrying. Under finding 2, retrying a same-module candidate against a changed output base is unsafe. A bounded internal retry is appropriate for CAS races caused by unrelated commits, but not for same-module movement.

   **Concrete fix:** Define distinct machine-readable outcomes:

   - `head-moved-rebaseable`: commit retries internally.
   - `stale-input`: compile and regenerate.
   - `base-output-changed`: regenerate or explicitly perform a three-way merge.
   - `write-conflict`: caller intervention/retry with a new transition.
   - `lock-contended`: operational retry without semantic reinterpretation.

   State which outcomes can publish blobs or provenance and which guarantee no semantic publication.

10. **[MEDIUM] “Dead napl” cannot be described as unconditionally derived.**

   > “Dead napl (derived over the graph plus declared entry points)”

   > “Entry points must include consumers outside the napl graph”

   External consumers cannot generally be proven complete from repository content. A declaration can prove that a known entry point exists, but absence from the declaration does not prove that no external package, downstream repository, or runtime loader consumes the module. The open entry-point syntax also affects graph identity but is absent from P2’s closure definition.

   **Concrete fix:** Rename the result to “unreachable from declared roots” and make the closed-world assumption explicit. Include the entry-point declaration document and its version in lint closures. For publishable libraries, default external-facing modules to roots or require an explicit closed-world policy before emitting removal proposals.

11. **[MEDIUM] Immutable-blob ingestion fixes the rev-1 candidate TOCTOU blocker, but archive handling remains underspecified.**

   The core blocker is fixed by:

   > “all verification and installation operate on the ingested blobs, never by re-reading harness paths”

   This is the correct authority boundary. However, “before extraction” does not specify defenses against symlinks, hardlinks, special files, duplicate archive names, decompression bombs, or entries whose normalized paths escape the candidate root.

   **Concrete fix:** Define ingestion as streaming regular-file bytes directly into the object store without materializing archive paths. Reject links, devices, unsupported modes, duplicate normalized paths, absolute/parent paths, oversized entries, oversized totals, and excessive compression ratios. Bind the canonical output manifest to the resulting blob hashes.

12. **[MEDIUM] The store and cache path model does not match the repository layout precisely enough.**

   The actual store is `src/.napl/store`, generated Rust is under `src/.napl/src/rust`, and the plan says only:

   > “a disposable derivation cache under `.napl/cache/`”

   It is ambiguous whether that means workspace-root `.napl/cache`, `src/.napl/cache`, or a cache adjacent to whichever store project discovery selects. Clone-path determinism also requires that discovered physical roots never enter canonical manifests.

   **Concrete fix:** Specify logical project-root, source-root, state-root, store-root, generated-root, and cache-root separately. Define discovery when multiple `.napl` directories exist and state that canonical paths are relative to the logical root, never the physical store path.

13. **[MEDIUM] The migration slices do not isolate handwritten and generated implementation boundaries before schema work.**

   The repository currently has 76 generated Rust crates, locked read-only, while handwritten CLI and LSP crates directly depend on generated orchestration crates such as `cmd_gen_io`, `process_run`, and `store_io`. `cmd_status` also performs recovery and commits move events through `cmd_gen_io`.

   S1 proposes:

   > “Canonical artifact, receipt, evidence, transition-plan schemas generated from NAPL source”

   while S2 only later extracts the pure application layer. This risks generating new schemas into the same dependency graph that still embeds generation and process execution, making the hard-invariant boundary difficult to enforce or test incrementally.

   **Concrete fix:** Add an initial dependency-boundary slice that identifies the future semantic crates, defines forbidden dependency edges, and separates store/query interfaces from `cmd_gen_io` before adding new schemas. Each slice should name which `.napl` sources generate which crates and how read-only generated files are regenerated through the foreground `napl gen` rule.

14. **[LOW] The provenance storage claims contradict the external-blob allowance.**

   > “The store is the system of record for all of it”

   but:

   > “raw evidence may live in an external blob store”

   A digest without accessible bytes cannot later be revalidated, migrated to a newer validator, or independently audited. Calling the local store the system of record overstates its authority.

   **Concrete fix:** Define the local store as authoritative for evidence descriptors and validation records, while raw evidence availability is separately classified as embedded, externally resolvable, or unavailable. Persist resolver identity and immutable object version where policy permits; never call inaccessible evidence provider-attested after the validating bytes can no longer be recovered.