1. **Blocker: artifact identity does not identify artifact bytes**

   > “Its identity is derived, not minted: `hash(workspaceSnapshot, storeSnapshot, selection, contractVersion)`”  
   > “verification recomputes the compile and compares”

   Two compilers can emit different module bodies, diagnostics, ownership constraints, or receipt requirements from those same four inputs while producing the same `artifactHash`. A buggy or compromised compiler could therefore reinterpret a receipt under an unchanged identity. “Contract version” is not sufficient unless every implementation change that affects output always changes it, which is unenforceable.

   **Concrete fix:** Define `artifactHash = H(domainSeparator || canonicalArtifactWithoutHash)`. Separately retain an `inputKey = H(canonical input manifest)` for cache lookup. Verification must reconstruct the complete canonical artifact, compare its bytes or artifact hash, and verify the compiler/schema implementation identity. Specify the hash algorithm, domain separator, tuple framing, and version-upgrade rules.

2. **Blocker: total prompt-to-line mapping contradicts the attribution model**

   > “Every generated line traces to a prompt and revision; every prompt region traces to its outputs”  
   > “These are content-provable facts about the mapping itself”  
   > “a claim that a code range implements one exact prompt sentence [is] not mechanically provable”  
   > “Initial output lines belong to the generating module and source revision.”

   The later section only proves module/revision ownership, not prompt-region correspondence. Range validity proves that a mapping is well-formed, not truthful. The current implementation likewise stores model-produced attribution separately from generated trees, with `TargetArtifacts.attribution` optional in [store_objects/src/lib.rs](/Users/omrikatz/Public/web/human-language/src/.napl/src/rust/store_objects/src/lib.rs:66).

   **Concrete fix:** Split the invariant into:

   - Derived ownership: every output byte belongs to exactly one module, target, transition, and source revision.
   - Reported semantic attribution: optional prompt-region-to-output-range claims, checked only for shape and bounds.
   - Derived ancestry: surviving output lines trace through accepted patches.

   Remove “every prompt region traces to its outputs” and “content-provable” for sentence/range correspondence, or introduce a deterministic structural mapping language that generation must explicitly consume.

3. **Blocker: candidate verification has a filesystem TOCTOU hole**

   > “NAPL independently calculates the base snapshot, candidate result snapshot, output manifest, and patches.”  
   > “Build the canonical semantic transition before acquiring the install lock.”  
   > “application takes the install lock and verifies every precondition”

   If the plan contains paths and hashes but application rereads candidate paths after planning, the harness can replace files, symlinks, directories, or mount contents between validation and installation. Acquiring only the install lock does not freeze an external candidate tree.

   **Concrete fix:** Ingest every candidate byte into NAPL’s content-addressed store before planning. Reject symlinks, devices, sockets, hard-link ambiguity, unsupported modes, and paths that change during ingestion. The transition must install only immutable blobs already addressed by hash, never reread candidate paths. Verify store objects before publishing the new head.

4. **Blocker: “atomic installation” is underspecified across store head and live generated files**

   > “either installs that exact plan atomically or reports a conflict”  
   > “successful application records the exact transition”

   A multi-file working tree plus store HEAD cannot generally be changed with one filesystem atomic operation. The current transaction layer uses ordered write/delete/mode steps and recovery markers, not a genuinely atomic tree swap. Readers may observe a partially installed live tree, a new HEAD with old files, or vice versa.

   **Concrete fix:** Define the authoritative publication point. Prefer immutable snapshot directories plus one atomic pointer swap, with all reads resolving through that pointer. If the user-facing tree must be materialized separately, classify it as a derived view and specify how readers detect and reject a mismatched installed-snapshot stamp. State precise crash states and recovery outcomes.

5. **Blocker: mapping-integrity enforcement omits essential invariants**

   > “no output is unattributed; no orphan output survives”  
   > “dependency and ownership constraints”  
   > “attribution completeness and bidirectional mapping integrity”

   The enforcement list does not define:

   - Exactly one owner versus at least one owner.
   - Whether ownership may overlap across modules or targets.
   - File-level versus byte/line-level coverage.
   - Empty files and final-newline ownership.
   - Deletions and moves across ownership domains.
   - Duplicate module names and canonical path collisions.
   - Dependency cycles and target-incompatible dependencies.
   - Prompt regions with zero outputs.
   - Split/merge ancestry and ambiguous repeated lines.
   - Whether generated manifests and workspace files are owned outputs.
   - Cross-platform case-folding and Unicode-normalization collisions.

   “Every prompt region traces to its outputs” is also impossible without defining what a prompt region is and whether prose headings, whitespace, frontmatter, and dependency declarations count.

   **Concrete fix:** Add a formal mapping model with total functions/relations and validation algorithms. Specify path domains, coverage units, overlap rules, zero-output semantics, move/split/merge ancestry, graph validity, and canonical error ordering. Include hostile fixtures for every invariant.

6. **Major: the determinism input boundary is incomplete**

   > “The workspace snapshot … [covers] every consumed input”  
   > “normalized source bodies”  
   > “Ambient environment is excluded.”

   “Workspace snapshot” is circular unless the discovery boundary is defined independently. Missing choices include symlink handling, file modes, line-ending normalization, BOMs, invalid UTF-8, Unicode normalization, case sensitivity, ignore rules, untracked files, target configuration outside `.napl`, generated compiler modules, and schema/compiler build identity.

   Normalizing source bodies also conflicts with “identical explicit input bytes”: distinct byte inputs can collapse to one semantic input without a declared normalization layer.

   **Concrete fix:** Specify a canonical input-manifest algorithm byte-for-byte: roots, include/exclude rules, path encoding, symlink policy, mode handling, text decoding and normalization, malformed-input behavior, and external target-description inputs. Distinguish raw workspace identity from normalized semantic document identity.

7. **Major: the receipt can attach misleading evidence to a valid transition**

   > “a harness that runs commands itself against a hashed candidate records first-party observations”  
   > “`measured`: observed by the harness with a named measurement method”  
   > “The first release does not … prevent a harness from lying”

   A dishonest harness can label invented gate results as `measured`; NAPL cannot derive that classification. A candidate hash alone also does not bind an observation to the command, executable bytes/version, working directory, environment, dependency state, stdin, network policy, or outputs tested. This does not alter generated bytes, but it corrupts the store’s asserted role as the system of record.

   **Concrete fix:** Make evidence levels principal-relative: `harness-attested`, not `measured`, unless backed by an independently verifiable execution attestation. Define an observation subject containing candidate tree hash, complete command specification, tool identity, working directory, declared environment/input digests, and output digest. Never expose “green” without also exposing issuer and validation status.

8. **Major: provenance acceptance lacks authorization, replay, and resource controls**

   > “Multiple receipts may refer to the same semantic transition.”  
   > “The store remains the system of record for everything external.”

   A harness can replay receipts indefinitely, attach contradictory claims, impersonate a producer when signatures are optional, or inject enormous evidence blobs and unbounded notes. Even if semantic identity remains unchanged, provenance queries, cost reports, ordinals, storage use, and “latest evidence” answers can be corrupted.

   **Concrete fix:** Define receipt identity as a hash of canonical receipt bytes, idempotent insertion, issuer namespaces, signature policy, size/count limits, conflict-preserving query semantics, and no implicit “latest wins.” Cost must accept explicit receipt hashes, not an ambient mutable selection. Provenance-only recording should not advance semantic HEAD or semantic ordinals.

9. **Major: provider validators violate the hard ownership boundary**

   > “semantic libraries … contain no … provider selection”  
   > “a registry dispatching on evidence media type, one generated NAPL module per provider format”  
   > “New providers are one new adapter module each; the core never changes.”

   A provider-format registry is provider selection, and generated provider modules incorporated into the NAPL binary or semantic dependency graph contradict the hard invariant. “The core never changes” is also misleading because the registry, dependency graph, and release artifact must discover or include each adapter.

   **Concrete fix:** Put validators in a separately bounded provenance-validation package or plugin ABI that semantic compilation cannot import. The core should know only a generic validation result schema and validator identity/hash. If validators remain in-tree, narrow the hard invariant explicitly to semantic compilation crates and enforce the dependency direction architecturally.

10. **Major: owned dead-surface detection is neither language-neutral nor sound**

    > “an exported symbol … that no dependent module references”  
    > “Derived … by scanning dependents’ generated content. Static content analysis, no execution.”  
    > “The one granularity that stays outside is intra-function dead code.”

    Identifying exports and references requires target-specific parsing, name resolution, re-export analysis, macro handling, conditional compilation, reflection, string-based lookup, and external consumers. Text scanning will produce both false positives and destructive false negatives. The repository currently has target adapters, but no general public-surface/name-resolution layer.

    **Concrete fix:** Restrict derived dead-surface findings to an explicit NAPL-owned interface manifest whose references are structurally encoded. Label target-parser findings as adapter-reported evidence. Do not auto-fix surface entries unless a target-specific soundness contract proves complete reference knowledge.

11. **Major: `lint --fix` proposes semantically unsafe edits**

    > “removing dead-mapped lines”  
    > “deleting a dead module’s outputs”  
    > “dropping a declared dependency that no generated content references”

    Removing arbitrary mapped lines can break syntax or change surviving code semantics. A module with no NAPL dependents may still be consumed externally. A dependency may be required for generation context even when its symbol name does not appear in generated text. These edits are deterministic, but determinism does not make them correct.

    **Concrete fix:** Limit automatic fixes to metadata-only repairs whose semantics are proven by the mapping model. Make code deletion and authored dependency removal proposed patches by default. Require an explicit entry-point closure and an interface-level dependency-reference model before deleting modules or dependencies.

12. **Major: “no gate concept at all” contradicts the artifact, receipt, store, and CLI design**

    > “the language has no gate concept at all”  
    > “external gate observations, when reported”  
    > “receipt requirements”  
    > “records command identity … exit status … to the store as evidence”

    NAPL plainly has a gate-observation concept in its public schema and query model. What was removed is gate enforcement and command selection, not the concept itself. Calling it nonexistent obscures the security boundary.

    **Concrete fix:** Rewrite this as: “NAPL does not define, select, execute, or enforce quality gates. It stores opaque or generically typed external command observations as provenance.” Remove `receipt requirements` from compile artifacts unless those requirements are strictly structural receipt-schema requirements, and rename them accordingly.

13. **Major: module-sliced and whole-graph equivalence is ill-defined**

    > “The former open question … is dissolved into presentation”  
    > “Compile modules separately and as a whole changeset, then prove each module artifact has identical semantic content.”

    Selection is part of `artifactHash`; whole compilation also contains waves, blockers, and potentially graph-wide diagnostics absent from a module slice. Therefore the artifacts cannot have identical semantic content without a defined nested per-module identity independent of the outer artifact.

    **Concrete fix:** Define a content-addressed `ModuleCompileUnit` whose hash excludes outer selection and scheduling presentation. Whole and sliced artifacts embed the same module-unit bytes, while their envelope hashes legitimately differ.

14. **Major: migration order temporarily makes the new contracts depend on the old nondeterministic generator**

    > “Slice 1: Generate canonical compile-artifact, receipt, evidence, and transition-plan schemas from NAPL source.”  
    > “Slice 5: Remove coding-agent and completion process paths.”  
    > “Replace machine-layer and LLM attribution writers with receipt and derivation paths.”

    Today, generated orchestration owns the agent loop, test gate, transaction, and machine/attribution derivation, as shown in [cmd_gen.rs](/Users/omrikatz/Public/web/human-language/rust/crates/napl-cli/src/cmd_gen.rs:1), while `napl-core` still publicly re-exports prompt-completion builders in [lib.rs](/Users/omrikatz/Public/web/human-language/rust/crates/napl-core/src/lib.rs:17). Generating the new trust-boundary schemas through this machinery before a deterministic bootstrap is established makes the contract itself depend on the system being removed.

    Slice 4 also needs the final mapping model, yet the old machine-layer/attribution writers are not replaced until Slice 5.

    **Concrete fix:** Insert a bootstrap slice before schema generation:

    1. Freeze checked-in generated schema bytes and add deterministic verification.
    2. Define the reduced derived mapping model.
    3. Extract immutable store ingestion and transition publication.
    4. Generate or hand-author the initial contract schema under explicit sanction.
    5. Only then ship compile/apply and remove old derivation paths.

15. **Major: read purity arrives too late**

    > “Slice 3: ship `compile`”  
    > “Slice 6: make reads pure”

    Current `status` performs recovery, move healing, commits events, reads PID/time, and enumerates target directories unsorted, visible in [cmd_status.rs](/Users/omrikatz/Public/web/human-language/rust/crates/napl-cli/src/cmd_status.rs:26). If compile or shared queries reuse current discovery/store startup paths, the supposedly pure API can inherit mutation and ambient-state behavior. The LSP also currently reads legacy sidecars directly.

    **Concrete fix:** Move read-path purity and snapshot-provider extraction ahead of public `compile`. Compile, status, LSP, and verification must consume the same immutable provider before any of them ships.

16. **Major: byte-identical corpus after every slice is incompatible with the stated CLI migration**

    > “Each slice ends with the corpus byte-identical except for previously sanctioned scenarios.”  
    > “Slice 3: ship `compile`”  
    > “Slice 5 … Retire `gen`”  
    > “Slice 6 … Ship `napl lint`”

    Adding commands changes help and unknown-command behavior; making status observational changes recovery scenarios; removing `gen` changes numerous goldens. “Except sanctioned scenarios” makes the invariant tautological unless sanctions are enumerated before each slice.

    **Concrete fix:** Attach a golden-change manifest to every slice, naming exact scenarios and expected semantic reason. Require every unlisted scenario to remain byte-identical.

17. **Minor: path canonicalization omits platform collision rules**

    > “Files use normalized workspace-relative paths.”

    Slash normalization alone does not address `..`, absolute prefixes, NUL, Unicode normalization, case-insensitive collisions, Windows reserved names, trailing dots/spaces, or archive path traversal.

    **Concrete fix:** Define a portable canonical path grammar and reject any candidate whose names collide after normalization on supported filesystems. Validate archive entries before extraction.

18. **Minor: validator failure semantics hide corrupted evidence**

    > “no match yields reported and never an error.”

    “No matching validator” and “matching validator rejected malformed or unauthentic evidence” are materially different. Downgrading both silently to `reported` allows corrupted evidence to look like merely unsupported evidence.

    **Concrete fix:** Use distinct outcomes: `unsupported`, `validated`, `invalid`, and `validator-error`. Invalid evidence may still be stored as reported bytes, but the failed validation must remain visible and must never be presented as an ordinary unsupported claim.

19. **Minor: take `napl apply`, but separate provenance-only recording**

    > “Leading candidate: `napl apply`.”

    **Position:** Use `napl apply` for the guarded semantic transition. It accurately names a state operation and avoids agent-workflow terminology. Do not combine every later evidence attachment with apply.

    **Concrete interface:** `napl apply --receipt <file> --candidate <dir-or-overlay>` ingests immutable blobs, verifies the recomputed artifact, and atomically publishes the semantic transition plus the initiating receipt. Use a separate `napl evidence record` operation for additional receipts or observations attached after publication. Both accept canonical JSON by file/stdin; candidate bytes use a directory only as ingestion transport, never as installation authority.

20. **Major: do not carry embedded `gen` into the deterministic release**

    > “one release with a deterministic retirement diagnostic, then removal.”

    **Position:** Deprecate `gen` in the last legacy release, then remove it in the first release claiming the hard invariant. Keeping functional embedded `gen` for one deterministic-compiler release directly violates “NAPL never invokes an LLM.” Making it an external-harness alias is explicitly forbidden, and leaving only a diagnostic provides little compatibility value.

    Removed lock/frontmatter keys are different: retain parse-only compatibility readers for at least one additional release because old repositories must remain inspectable and migratable. They must emit deterministic diagnostics and never affect artifact bytes. Thus:

    - `gen`: warn in the preceding legacy release, absent in the deterministic release.
    - Removed configuration keys: parse and diagnose for one full deterministic release, remove only in the next versioned breaking release.
    - Historical store readers: retain longer, as already required by the history-preservation promise.