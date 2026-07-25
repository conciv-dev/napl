# Tutorial curriculum: the whole language, start to end

Date: 2026-07-25. Status: rev 5, review chain COMPLETE, awaiting maintainer approval. Five adversarial rounds (gpt-5.6-sol): r1 rethink structural, r2 rethink contract-level, r3 rethink on four residuals, r4 closed three and found one new gap, r5 APPROVE WITH FIXES, both applied: the matching honesty claim is a recorded-transition argument (deterministic stages state-determined, model response presented as a recording, never the unique outcome), and the harness sets and records NAPL_FIXED_NOW per command so journal timestamps are byte-authentic with no normalization rewriting. The state-graph replay architecture is stable across all rounds.

## Design constraints

1. The language is small: four frontmatter keys (`module`, `targets`, `deps`, `crate`), a prose body, the gen loop, gates, attribution, drift, reconcile. The curriculum covers the LANGUAGE. CLI and project operations (init internals, watch orchestration, hooks) are documentation, not lessons.
2. Honest gating: a lesson completes only through the learner's proven action. No boolean that survives a later corrupting edit, no check a deleted file passes, no output shown that the learner's actual state did not produce.
3. `tests:` frontmatter is scheduled for removal (approved plan). The curriculum never teaches the syntax going forward, AND slice T1 migrates the four SHIPPED Part 1 lessons off it: starter files, solutions, lesson prose, and generated fixture JSON all drop `tests:` (legal today, the key is optional; no dependency on the strict schema flip), 1.1's frontmatter walkthrough reduced to `module` and `targets`. Lesson 2.1 reuses the MIGRATED greeting prompt. The exact-cases directive lesson (3.1b) ships only after `::: test` exists and is owned by the tests-removal plan; the derived/sanctioned TEST GATE is taught there too, not before it exists.
4. Engines: `none` (shipped), `replay` (state graph, below), `live` (optional capstone add-on only). The shipped 1.1 copy promising "load a local model" is amended in T1 with the same Part 1 migration commit.
5. Fixture recording happens only after the command contracts a lesson depicts are stable: all recording is AFTER the rust-final gate. The replay ENGINE (site code) is built before that against synthetic fixtures.
6. Repository copy rules apply to all lesson prose and UI: no "pane"/"panel" in user-facing text, no em dashes, no emoji beyond the two file aliases.
7. Command vocabulary in lessons and check payloads uses stable curriculum-owned semantic identifiers defined in this plan, mapped to the CLI's actual recorded wording inside the fixture. Manifests never embed CLI strings. Corpus confirmation (pre-T2) validates the COMMAND MAPPINGS of these identifiers against the post-rust-final conformance corpus; it never redefines the semantic enum. If a mapping cannot be validated, the enum correction is a T0 contract amendment completed before any T2 content validation.

## The replay engine: a recorded state graph

### Fixture schema (closed, versioned)

A replay fixture is a directed graph recorded from real toolchain runs.

- Node: a complete normalized project snapshot, content-addressed. `nodeId = hash(normalized tree)`.
- Normalization (versioned as `normalizationVersion`, stored in the fixture): LF line endings, repo-relative paths, file mode reduced to executable bit, UTF-8 NFC, transient files excluded by an explicit recorded exclusion list (target/, node_modules/, .DS_Store), missing file and empty file distinct. Changing normalization is a fixture-format version bump.
- `commandId` is a closed curriculum-owned enum, separate from `workflow-action.actionId`: `gen` (maps to `napl gen <target> [--module]`), `gen-force` (maps to `napl gen <target> --force`), `reconcile` (maps to `napl reconcile <target>`). These are the only commands lessons record; blame in 5.1 is a UI query over recorded state, not a command edge, and watch is not taught. Mappings are validated against the post-rust-final corpus pre-T2 under constraint 7, same ownership rule as actionIds.
- Edge: `{edgeId, commandId, canonicalArgs, sourceNodeId, preCommandNodeId, targetNodeId, result}`. `edgeId` is stored and unique, derived canonically as `hash(commandId, canonicalArgs, preCommandNodeId)`; the build validates uniqueness and referential integrity. `canonicalArgs` is the sorted, normalized argument serialization defined by the fixture format. `sourceNodeId` is the node the learner's played history last reached; `preCommandNodeId` is the hash of the workspace the command was invoked on (source node plus the learner's accepted mutation); `targetNodeId` is the post-command snapshot. `result` carries the recorded observable output (mapl reply, generated files, gate error, drift report) with its own content hash. Error edges are ordinary edges with `targetNodeId == preCommandNodeId` and an error-classed result; never synthesized.
- Matching is STATE-based: a command run selects the unique edge matching `commandId + canonicalArgs + preCommandNodeId`. The honesty claim is a RECORDED-TRANSITION claim: the stored result was produced by a real toolchain run from exactly this pre-command state. Deterministic surfaces (parsing, gates, generation numbering, journal ordering) are functions of that state; the model response is not, and the fixture presents it as a recording, one authentic outcome from that state, never the unique possible one. Nodes embed the complete `.napl/` state (journal, map, attribution, locks), so byte-identical trees are identical project states and a convergent session receives an authentic recorded transition from its exact state; genuinely different histories cannot converge on identical trees because their journals differ. `sourceNodeId` stays in the edge as recorded provenance and for graph validation; it does not participate in matching. Duplicate edges on the matching tuple are a fixture build error. PATH enforcement is not matching's job: the session keeps an ordered played-edge log, and `replay-sequence` reads that log, so skipping a required step is caught by checks even when states repeat (error edges and no-op edges leave the tree unchanged by design and may be replayed; each play appends to the log). No match: a neutral notice naming which files diverge from the nearest recorded state. The engine never plays a result for a state that did not produce it.
- Accepted phrasings are enumerated: each accepted variant is its own recorded edge from its own real run, subject to a hard per-lesson edge budget. Unrecorded but grammatically valid variants get the guided-path notice; the lesson prose says so honestly.
- Fixtures carry `fixtureFormatVersion`, `toolchainContractVersion`, backend and model identity, and the recording command manifest. Never hand-written, never copied between edges; the harness enforces one real run per edge.

### Recording harness

An authoring harness drives the REAL napl CLI over a declared seed recipe (starter tree plus an ordered list of mutations and commands) in a hermetic temp workspace: pinned toolchain binary (digest recorded), pinned agent backend, network only to the model backend, no package-manager side effects outside the workspace. Timestamps: the harness sets `NAPL_FIXED_NOW` for every command and records the value per edge, so journal timestamps are byte-authentic and reproducible; normalization performs NO content-level timestamp rewriting (its scope stays line endings, paths, modes, encoding, exclusions), and blame in 5.1 displays the recorded fixed timestamps as-is. Absolute paths outside the workspace never appear because the workspace is the hermetic root. Capture is failure-atomic: a run that dies mid-graph writes nothing. Output goes to `content/tutorial/<lesson>/replay/`. Multi-generation seeds (5.1) are produced by the harness executing the full recipe sequentially, so journal, attribution, map, and locks are mutually consistent by construction.

### Staleness and CI

CI validates deterministically and never re-runs a model:

- Schema and referential integrity: every edge's ids resolve, edgeId derivation and uniqueness hold, result hashes match stored content, normalization version supported.
- Deterministic-stage replay: stored INPUT trees run through the toolchain's deterministic stages only (parse, frontmatter validation, gate predicate checks, state transitions) and must reproduce the stored deterministic outputs. Stored model output is data, separated in the fixture from deterministic post-processing, never re-derived.
- Version gate: fixtures pin `toolchainContractVersion`. A toolchain release that changes any recorded surface bumps the contract version; CI rejects stale fixtures deterministically. The fix is human re-recording, producing a new fixture; no flag-list heuristic.

### Check kinds (closed schema, implemented in @napl-lang/editor)

- `replay-node {nodeId}`: the learner's current normalized workspace matches the node AND the session's played-edge history reaches it. Any subsequent edit that leaves the node invalidates the check live.
- `replay-sequence {steps: edgeIdGroup[]}`: each step is a group of edge ids, satisfied by playing ANY edge in the group; the steps were played this session in order and the final edge's target node currently holds. Groups express enumerated variants (the learner's chosen phrasing) without weakening the required path; a direct jump to a terminal state has not played the earlier steps and does not complete.
- `attribution-selected {generatedRangeId, promptSentenceId, genId}`: the learner selected the generated range whose attribution resolves to that sentence in that generation. Live invalidation: the selection clears if the underlying range, sentence, or generation context changes or disappears after selection (workspace edit, fixture state change); the check holds only while the selection is live and resolvable.
- `workflow-action {actionId}`: the learner drove the recorded edge whose semantic action matches. Curriculum-owned enum: `reconcile-amend` (maps today to `napl reconcile <target>`), `drift-discard` (maps today to `napl gen <target> --force`; deliberately NOT a reconcile resolution). Invalidation: the check binds to the action edge's target node like replay-node; leaving that node invalidates it.
- Existing kinds unchanged (`no-diagnostic`, `frontmatter-key`, `prompt-contains` with justification).
- Build-time validation, per check: every replay lesson checks in a canonical solution TRACE (ordered mutations and commands) AND every state-sensitive check declares its own invalidator (a specific mutation or action). The content build executes the trace, asserts each check passes at its intended step, then applies each check's invalidator to an ISOLATED copy of that step's state and asserts that check individually fails (isolation so one invalidator cannot mask another). A lesson whose only checks are selections (2.3, 5.1) declares selection-clearing invalidators (edit the prompt sentence, switch generation). A static solution state is never used for replay lessons.

## Curriculum (12 new lessons; 16 shipped total with Part 1; 17 counting the deferred 3.1b slot)

### Part 1: First prompt (SHIPPED, 4 lessons; migrated in T1)

T1 migration: drop `tests:` from all four lessons' files, solutions, prose, and fixture JSON; amend the 1.1 closing hint to describe recorded runs.

### Part 2: The machine replies (replay, 4 lessons)

- 2.1 Your first gen. Run the recorded gen on the migrated greeting prompt; read the machine reply and generated source. Checks: replay-node(clean-gen).
- 2.2 Reading the mapl. Every mapl section taught against an authentic fixture: understanding, assumptions, notes, flags. Fix the flagged sentence, re-run. Checks: replay-sequence([flagged-run], [clean-run]).
- 2.3 Every line has a reason. Find which sentence produced the error branch and select it. Checks: attribution-selected.
- 2.4 Ambiguity is a diagnostic. Ambiguous starter sentence, recorded ambiguity entry, small authored set of accepted rewrites (each a recorded edge, one group). Checks: replay-sequence([ambiguous-run], [clean-run variants]).

### Part 3: The contract (replay, 3 lessons)

- 3.1 Exact behavior in prose. Boundary behavior stated as prose the agent cannot misread; learner adds the missing boundary sentence; recorded runs show the difference. No `tests:` anywhere. Checks: prompt-contains (justified), replay-sequence([loose-run], [pinned-run]). 3.1b (deferred slot, owned by the tests-removal plan): `::: test` directives, the sanctioned-case loop, and the derived test gate, after that feature ships.
- 3.2 The gates. No-op gate via cosmetic edit (recorded zero-change run), deps gate via undeclared use (recorded error edge), then declared-dep clean run. Checks: replay-sequence([noop-run], [deps-error], [clean-run]).
- 3.3 Targets and layout. Add `rust` to `targets:` on the smallest supported module; recorded graph carries the complete generated project layout, including per-module crates by default and the `crate:` key grouping sibling prompts into one crate (shown on a two-prompt example in the same fixture). Recorded after the rust-final gate. Checks: frontmatter-key(targets), frontmatter-key(crate), replay-node(dual-target-gen).

### Part 4: Drift (replay, 3 lessons)

- 4.1 The compile error of NAPL. Edit the generated file, drift detected, read the report. Checks: replay-node(drifted); undoing the edit leaves the node and invalidates.
- 4.2 Reconcile: amend. The drift carries a real improvement; reconcile translates it into a prompt amendment; re-gen resolves. Checks: workflow-action(reconcile-amend), replay-node(reconciled).
- 4.3 Discarding drift. The drift was a hack; discard through the real workflow (forced regeneration from the unchanged prompt). Checks: workflow-action(drift-discard), replay-node(restored).

### Part 5: History (replay, 1 lesson)

- 5.1 blame and the journal. Harness-produced three-generation project (sequential seed recipe); learner answers "which sentence and which gen produced this line" by selection. Checks: attribution-selected with genId. (Init tour and watch lessons stay cut: project operations, moved to a "Running NAPL locally" docs page in the vscode-docs slice.)

### Part 6: Capstone (1 lesson, replay with optional live)

- 6.1 Finish the module. Constrained completion with a FIXED insertion order prescribed by the lesson (statement A, run, statement B, run, sharpen, run); order is observable because a run is required after each insertion. Exact graph:
  - Step 1: insert statement A (two accepted phrasings A1, A2 given in prose), run. Two recorded edges (incomplete-run result flagging missing behavior B).
  - Step 2: insert statement B using the naive phrasing the lesson supplies verbatim, run. Two recorded edges (one per A variant; ambiguity result anchored to B).
  - Step 3: sharpen B (two accepted sharpenings), run. Four recorded edges (two A variants times two sharpenings; clean result).
  - Total: exactly 8 recorded run edges, all with distinct `preCommandNodeId`, no duplicate-tuple conflicts. Anything outside the inventory gets the guided-path notice, stated in the lesson prose.
  - Checks: replay-sequence([A1-run, A2-run], [naiveB-run x2], [clean-run x4]) plus no-diagnostic. The ambiguity step is mandatory by construction; typing a final phrasing directly and running once has not played steps 1 and 2 and does not complete.
  - Optional live section after completion: instructions to run the same prompt through the real napl CLI locally; additive, never required.

Coverage, stated precisely: all four frontmatter keys, body prose discipline, the full mapl surface, attribution, ambiguity, no-op and deps gates, multi-target and crate layout, drift, amend and discard workflows, journal and blame. Not covered by design: init internals, watch orchestration, hooks, state layout (docs page), and the test system (sanctioned cases AND the derived test gate: both 3.1b, blocked on the tests-removal feature).

## Sequencing and slices

1. T0 (after the two-pane playground slice; parallel to remaining selfhost work): replay engine: state-graph player, check kinds with trace-based build validation, recording harness, CI fixture validation. Proven against synthetic fixtures only.
2. T1 (after the rust-final gate): Part 1 migration (tests: removal from lesson content + 1.1 copy amendment) and Part 2 recording, one slice.
3. T2: Parts 3 and 4. Workflow-action command mappings validated against the post-rust-final conformance corpus before recording; a mapping failure is a T0 contract amendment first.
4. T3: Parts 5 and 6, the "Running NAPL locally" docs page, live-section instructions.
5. 3.1b: after `::: test` ships, owned by the tests-removal plan.

Each slice: full verification battery, screenshots, adversarial review, commit.

## Review round 3 and 4 findings and dispositions (r2 dispositions 1, 2, 6, 8, 9, 10, 11, 12 confirmed held by r3; r3 dispositions 2, 3, 4, 5 confirmed held by r4)

1. Edge identity and history (r3 HIGH, r4 HIGH): resolved in rev 5 by making the honesty argument precise instead of inventing history-sensitive matching: matching is state-based on `commandId + canonicalArgs + preCommandNodeId`; nodes embed full `.napl/` state so identical trees are identical states and results are state-determined; the over-strong "never a different history" claim is retracted; path guarantees live exclusively in the session played-edge log consumed by `replay-sequence`.
2. Trace validation insufficient per check (r3 HIGH): fixed, per-check declared invalidators, isolated-state pass-then-fail proofs, selection-lifetime rules; r4 confirmed, isolation note added.
3. Scope contradictions (r3 HIGH): fixed, `crate:` fourth key taught in 3.3, test gate assigned to 3.1b; r4 confirmed.
4. 6.1 inventory (r3 HIGH): fixed, fixed-order 8-edge inventory; r4 verified the arithmetic and the bypass impossibility.
5. `workflow-action` rename and enum ownership: closed per r4; the missing ordinary command enum (r4 MEDIUM) is now the closed `commandId` set {gen, gen-force, reconcile} with the same ownership and pre-T2 mapping validation.
