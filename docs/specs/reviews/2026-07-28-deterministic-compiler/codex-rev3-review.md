1. **CRITICAL: Shared aggregates contradict P2’s write-conflict rule**

   **Text:** “its write set: the output paths and derived records it produces” and “Two operations conflict when their write sets overlap” ([plan:22](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:22)). Later: “Shared aggregates ... cannot belong to any single module’s write set” and concurrent commits both regenerate the crate manifest ([plan:438](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:438)).

   Both transitions physically produce the same manifest path. Under P2 as written, their write sets overlap and they must conflict. Excluding that path from both write sets violates the earlier requirement that output paths and derived records be declared.

   **Concrete fix:** Split footprints into:

   - semantic writes, such as member-set changes;
   - derived projections, such as the manifest materialized from the accepted merged head;
   - physical install paths.

   Define conflicts over semantic writes plus invalidated reads, while physical projection overlap is resolved by recomputing once from the winning merged head. Update gate 22 to assert both semantic commutativity and installed-manifest correctness. Until this is done, the replacement conflict axiom remains internally inconsistent.

2. **CRITICAL: S3 cannot compile the existing repository before recorded surfaces exist**

   **Text:** Dependents’ `inputKey`s require “recorded surfaceHashes, store facts, not scans” ([plan:107](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:107)). S3 ships compile and exposes `inputKey`s ([plan:664](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:664)), but surface extraction and recording first appear in S4 ([plan:669](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:669)).

   The current store predates recorded surfaces. S3 therefore cannot construct direct-dependency closure manifests for the existing 76-crate graph without either scanning on demand, which the spec prohibits, or inventing absent hashes.

   **Concrete fix:** Add an S2 migration/bootstrap step that extracts, validates, and commits surfaces for every current module and target before S3. Gate it with full-store re-extraction equality and a refusal path for legacy outputs that violate the new surface grammar. S3 must depend on that migrated head.

3. **HIGH: Target identity is absent from `inputKey` and the P2 read set**

   **Text:** `inputKey` hashes source, direct dependency surfaces, placement, entry-point version, and `contractVersion` ([plan:58](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:58)). Target definitions independently carry `targetVersion` and are content-addressed store data ([plan:548](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:548)).

   A target grammar, extractor, or placement-definition update can change a module slice without changing any listed `inputKey` component. Commit recomputes the slice, but the decision table only rechecks `inputKey` and `baseStateKey`, leaving no specified stale outcome for target-definition movement. “Per module” is also insufficiently scoped when the same module supports multiple targets.

   **Concrete fix:** Make `inputKey` per module and target, and include target name plus the exact target-definition hash or `targetVersion`. Add that identity to P2’s read set, the closure manifest, receipt verification, and the `stale-input` definition. State whether `contractVersion` bumps for target-package changes or whether the target hash is the sole discriminator.

4. **HIGH: The commit outcome taxonomy does not cover most commit failures**

   **Text:** “Failure returns one of the decision-table outcomes” ([plan:411](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:411)). The table contains only staleness, write conflict, and lock contention ([plan:153](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:153)).

   The same pipeline can reject invalid archives, path violations, oversized evidence, receipt mismatches, damaged objects, invalid surface grammar, unsupported target definitions, schema/version mismatches, and I/O or durability failures. Gate 25 even requires a “mapping-integrity failure,” which is not a listed outcome.

   **Concrete fix:** Separate semantic concurrency outcomes from terminal validation, integrity, resource-limit, unsupported-version, and operational error classes. Pin their machine-readable codes, publication guarantees, retryability, and exit codes in S1.

5. **HIGH: Rust’s promised named re-export behavior contradicts syntactic extraction**

   **Text:** “`pub use` of a named item is allowed and resolves into the surface” ([plan:113](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:113)). Later: “The recorded surface is syntactic by definition: extraction resolves written text, not semantics” ([plan:569](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:569)).

   Tree-sitter can identify the written re-export path, but cannot resolve the exported item’s signature, visibility chain, aliases, conditional compilation, or external-crate origin without semantic name resolution. An 83-file agreement spike demonstrates agreement over that corpus, not sound resolution in the allowed language.

   **Concrete fix:** Either prohibit all re-exports in surface-bearing code, or define the surface record for a named re-export as the unresolved written binding only and explain why that is sufficient for dependent invalidation. If resolved signatures are required, fund a semantic resolver and stop describing the extractor as syntactic.

6. **HIGH: Delete, placement, and roots operations do not have complete normative footprints**

   **Text:** P2’s example read set is module-local ([plan:25](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:25)). Unreachable analysis depends on declared roots and the reachability graph ([plan:225](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:225)), while moves and placement are metadata transitions ([plan:484](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:484)).

   Missing declarations include:

   - Module deletion must read the roots identity, reverse-dependency edges, current surface, ownership records, and relevant shared-member set. It writes the surface tombstone, module-state removal, all old output paths, and member-set delta.
   - Placement change must read old and new placement definitions, collision-domain ownership, and container membership. It writes both old and new paths.
   - Roots change must write the roots identity and graph selection state. An unreachable-removal plan must become stale if roots change, even if no dependent commit occurs.

   Gate 23 covers only a new dependent racing deletion. It does not cover a root addition, placement collision, module rename, or target-definition change.

   **Concrete fix:** Add a normative operation-footprint table for compile, commit, module deletion, move/relayout, roots/config edits, `lint --fix`, restore, and GC. Add root-change-versus-removal and placement-collision races to the gates.

7. **HIGH: “Formats are the standard” creates unfunded compatibility obligations**

   **Text:** “Alternate implementations are legitimate once they pass the compliance suite” ([plan:528](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:528)). No migration slice owns publication or implementation of that suite, and none of the 25 gates runs an independent implementation.

   Demoting the binary commits the project to more than schemas:

   - normative decoder rejection and resource limits;
   - unknown-field and version-negotiation rules;
   - backward compatibility and migration policy for every persisted format;
   - independent hash and canonical-serialization vectors;
   - partial/corrupt-object behavior;
   - concurrency and crash semantics for alternate `commit` implementations;
   - a versioned compliance runner not coupled to reference-implementation internals.

   The current conformance corpus is declared the sole specification of CLI behavior, while this section makes data formats and transactional behavior independently normative. The relationship is not defined.

   **Concrete fix:** Add a dedicated slice before any alternate implementation is blessed. Its deliverables should include published normative schemas, hostile fixtures, golden hash vectors, compatibility policy, an implementation-neutral compliance runner, and at least one genuinely independent read-only implementation. Define which corpus governs CLI presentation and which suite governs formats and semantics.

8. **HIGH: The targets-as-data conclusion exceeds what the spikes establish**

   **Text:** “Adding a language changes zero core code” ([plan:548](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:548)). The same section concedes that a target includes “a thin conforming extractor” ([plan:564](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:564)) and that placement was only “paper-validated” for several languages ([plan:581](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:581)).

   The spikes can support corpus agreement for the tested Rust and TypeScript subsets. They cannot prove:

   - completeness for arbitrary legal source;
   - future tree-sitter grammar compatibility;
   - zero core changes for scanner-backed grammars or new signature forms;
   - adequacy of seven placement primitives for arbitrary build systems;
   - sound handling of language-specific visibility, conditional compilation, package metadata, declaration merging, overloads, or content-coupled filenames.

   **Concrete fix:** Replace “changes zero core code” with a falsifiable extension contract: no changes to named core interfaces for targets satisfying specified capabilities. Require every target to pass reference-parity, malformed-input, adversarial visibility, determinism, grammar-upgrade, placement, and manifest fixtures. Mark Go, Java, and Python support as unproven until executable spikes pass.

9. **HIGH: S4 claims lock-free reads before S8 removes read-side mutation**

   **Text:** S4 ships the concurrency redesign ([plan:669](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:669)), while S8 later removes status recovery writes and makes status/LSP/blame/cost mutation-free ([plan:694](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:694)). Yet the permanent S4-era guarantee says porcelain reads are lock-free and reads never delay ([plan:123](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:123)).

   Until S8, inherited read commands may still recover, heal, relock, or publish state. Consequently S4 cannot truthfully ship or gate the stated concurrency model across the CLI.

   **Concrete fix:** Move the pure-read conversion before S4, or explicitly keep S4 internal and unreleased until the former S8 obligations pass. Run the lock/read audit before declaring the concurrency contract active.

10. **MEDIUM: `contractVersion` enforcement is asserted but not operationally testable as written**

    **Text:** “a semantic-output change without a contractVersion bump fails release” is folded into gate 4 ([plan:46](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:46), [plan:706](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:706)).

    Gate 4 otherwise compares environment variants of one implementation. That cannot detect an implementation change whose output differs from the prior release. It needs a cross-revision baseline.

    **Concrete fix:** Persist the previous release’s canonical corpus outputs keyed by `contractVersion`. CI must compare current outputs against that baseline and require either byte identity or an explicit version bump plus sanctioned new vectors.

11. **MEDIUM: Embedded raw evidence lacks a bounded-ingestion contract**

    **Text:** “Raw evidence is embedded in the store” ([plan:459](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:459)). Candidate archives receive entry, total-size, and compression-ratio limits ([plan:378](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:378)), but receipt evidence has no corresponding limits.

    A validly shaped receipt can therefore force unbounded parsing, hashing, storage, and later query/render costs.

    **Concrete fix:** Pin per-evidence, per-receipt, nesting, decoded-size, and validator-work limits in S1. Store oversized evidence as a rejected receipt outcome, not partially published provenance. Add hostile evidence fixtures.

12. **MEDIUM: Several required release properties have no verification gate**

    The 25-gate list omits direct coverage for:

    - S5 regenerating and rebuilding the deterministic core before `gen` removal;
    - format compliance by an implementation other than the Rust binary;
    - target extractor parity, grammar upgrades, malformed files, and target-definition determinism;
    - roots changes racing unreachable removal;
    - placement moves racing another placement into the same destination;
    - module deletion removing all owned outputs, surface records, and aggregate membership;
    - all observational commands succeeding on a read-only workspace without mutation;
    - GC not blocking or deleting objects reachable from a concurrently advancing head;
    - the language executing no target toolchain. Gate 24 checks provider machinery but not process execution;
    - S7’s 76-crate relayout preserving buildability, ownership, surfaces, and blame;
    - evidence-size limits and hostile decoders.

    **Concrete fix:** Expand the gate battery or map each item to an existing gate with explicit assertions. In particular, make the S5 bootstrap acceptance and S7 relayout acceptance numbered release gates.

### Prior-review blocker audit

The principal rev-1/rev-2 corrections are genuinely present:

- The closure-intersection blocker is directly replaced by read/write invalidation semantics: “Two operations conflict when their write sets overlap, or when one’s accepted write changes a content identity in the other’s read set” ([plan:30](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:30)). Finding 1 above is the remaining aggregate exception that prevents full closure.
- Compiler identity is now named: `contractVersion` covers canonical serialization, hashing, schemas, target surface grammars, and byte-affecting rules ([plan:46](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:46)). Finding 10 concerns enforcement, not absence.
- Whole-compile and per-module identities are cleanly separated: `sliceHash` binds receipts while `artifactHash` is explicitly not a commit precondition ([plan:69](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:69)).
- Direct-dependency invalidation and absorption are correctly stated ([plan:58](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:58)). The unresolved gap is target identity, finding 3.
- Same-module output movement is covered by `baseStateKey` ([plan:65](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:65)).
- Surface authority has moved to commit-time derived store data, with grammar rejection ([plan:88](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:88)). The remaining contradiction is named re-export resolution, finding 5.
- Inherited behavior and new work are now separated explicitly ([plan:129](/Users/omrikatz/Public/web/human-language/docs/specs/2026-07-27-deterministic-compiler-plan.md:129)).
- Closure rechecking, bounded installation, shared-aggregate redesign, bootstrap-before-gen-removal, dedicated relayout, declared roots, and embedded evidence are all assigned in the text. Their remaining deficiencies are specification/gating issues identified above, not missing acknowledgment.
- The decision table resolves the previous concurrency ambiguity, but the public failure taxonomy remains incomplete, finding 4.

**Verdict:** Rev 3 is substantially stronger, but it is not fit to commit as the campaign’s governing specification. The blockers are the shared-aggregate contradiction with P2, S3’s dependency on surfaces that do not exist until S4, missing target identity in `inputKey`, and the incomplete commit outcome contract. The surface re-export contradiction and unfunded standards/compliance obligations should also be resolved before approval.