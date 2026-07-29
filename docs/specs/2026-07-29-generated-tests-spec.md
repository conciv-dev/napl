# Spec: generated tests, the oracle as a first-class module output

Date: 2026-07-29
Status: draft for review, standalone workstream. Not part of the
references-first plan phases; sequenced independently after Phase 2b
lands. Supersedes the hand-maintained tests convention once accepted.

## The problem

Live tests under `crates/<crate>/tests/` are today a hand-maintained
seam outside every module's owned globs. The seam exists for one
load-bearing rule: a regeneration must never rewrite the tests that
judge it in the same transition. But the implementation of that rule is
blunt and costs three things the language claims to care about:

1. No linkage. Nothing verifies that every `::: test` case has a live
   test proving it. Coverage of the pinned spec is an unchecked claim
   held up by agent discipline.
2. No attribution. Live tests are the only category of code in the
   workspace with no prompt mapping, no staleness, no hover, no blame.
   The code that certifies everything is itself outside the system.
3. False provenance story. The same class of agent that generates the
   code hand-writes the tests. The seam prevents rewrite-in-transition;
   it never prevented authorship capture, so hand maintenance buys no
   trust that generation would lose.

## The rule that must survive

Frozen oracle per transition: the candidate tree of a code
regeneration must not contain, and its transition must not install,
any path under the test ownership of the module being regenerated.
Green certifies the candidate against tests it could not touch. Every
design decision below serves this rule.

## The design

Tests become generated, owned, and attributed, under an ownership
disjoint from the code they judge.

- Each module's `::: test` cases remain where they are: Fable-authored
  prompt bytes, part of the module's source, with line positions.
  Cases are the test spec; nothing about authoring changes.
- Test code ownership is a separate slice. For each module M with
  target rust, a derived test slice `M/tests` owns
  `crates/<crate>/tests/<module>_*.rs` (exact grammar to be fixed in
  the amendment). Owned globs stay disjoint by the existing commit
  invariant: the code slice never owns test paths, the test slice
  never owns code paths.
- A code candidate containing a test path is `invalid-candidate`,
  exactly as a candidate containing a manifest path is today. Same
  enforcement point, same outcome, no new machinery class.
- The test slice regenerates only when its inputs change: the module's
  `::: test` cases (extracted as a case manifest with content hash),
  the module's recorded public surface (tests compile against it), and
  the contract version. A code-only regeneration leaves the test
  slice's inputKey unmoved and its outputs untouched.
- Test generation goes through the same guarded add/commit with its
  own attribution map: each generated test function maps to the prompt
  lines of the case it proves. Hover on a case shows its test;
  staleness on a case edit marks its test stale; blame works.
- An oracle change is therefore always one of two visible events: a
  Fable-authored case edit (git diff on the prompt, staleness, review)
  or a surface change that re-keys the test slice. Silent oracle drift
  ceases to exist as a category.

## Linkage becomes checkable

With tests attributed to cases, the coverage claim closes:

- Every case must have exactly one attributed test function; a case
  with none, or a test attributed to no live case, is a status-level
  finding on the test slice (grammar and severity fixed in the
  amendment).
- The existing lint tier gains the check for free: it is a pure read
  over two attribution maps.

## The generation workflow is API-driven

The agent regenerating a test slice authors through the language's own
surface, never a raw file read, closing the loop the prompt-authoring
gaps note demands:

1. Discover the work: query the linkage findings for the module
   (cases with no attributed test, tests attributed to no live case).
   The findings are the work list; an empty list means the slice is
   current and nothing regenerates.
2. Read each case: `napl q` already serves every case as structured
   data with its exact prompt lines, `{name, given, expect, lines}`,
   committed or working-tree. The case body is the test's complete
   spec; the `lines` value is the attribution claim, handed to the
   agent rather than reconstructed by it.
3. Read the surface the test compiles against: the module's recorded
   public surface, served from the store.
4. Author the test functions, one per case, and emit the attribution
   map mechanically: test function span maps to the case's `lines`.
   Nothing about the mapping is judgment; it is a join over data the
   API supplied.
5. Validate and land through the same door: `napl check` on anything
   prompt-side, then `add` with the attribution map, then `commit`.

The attribution map for a test slice is therefore derived from queries,
not invented by the model, which removes the map-authoring errors seen
in code regens (off-by-one prompt ranges) for the test path entirely.

## Sequencing and interaction with regeneration

- A full wave orders naturally: code slices regenerate first, test
  slices after, because tests input the recorded surface. Within one
  wave the frozen-oracle rule still holds per transition: when module
  M's code candidate is judged, the installed tests judging it are the
  committed ones, generated from the cases as they stood at their last
  test-slice commit.
- A case edit intended to change behavior therefore lands in two
  steps: the case edit re-keys the test slice (new oracle, explicit,
  attributed), then the code regeneration is judged against the new
  oracle. The two transitions are separately visible in history.
- Bootstrap: the existing hand-written tests are the initial corpus.
  Migration adopts them file by file into test-slice ownership with
  attribution maps written during adoption; nothing is rewritten
  wholesale, and the battery never goes red during migration.

## What this does not fix, said plainly

- A generated assertion can be weaker than its case intends. That risk
  exists today with hand-written tests by the same model class;
  generation inherits it, does not create it. The lint-tier witness
  check remains the answer, and case review remains human.
- Fixtures and harness helpers shared across tests need an ownership
  decision (likely a shared test-support slice with law-style
  attribution); the amendment must fix this before adoption.
- The napl-store crate's ported tests stay outside: they are ported
  legacy property, not generated, and remain the one hand seam, stated
  as such.

## Acceptance gates for the eventual amendment

1. A code candidate touching an owned test path is rejected
   `invalid-candidate`, pinned by case.
2. A code-only regen leaves every test byte identical, pinned by case.
3. A case edit re-keys only its module's test slice, pinned by case.
4. Every existing `::: test` case in every module has an attributed
   generated test after migration, and the linkage check reports zero
   findings.
5. Full battery green before and after every migration step.

## Open questions for review

- One test slice per module, or one per crate? Per module keeps
  attribution tight; per crate matches the existing tests directory
  layout and the derived-projection convention.
- Should the case manifest hash ride the code slice's inputKey too, so
  a case edit also re-keys the code module (forcing the two-step to be
  deliberate), or only the test slice's?
- Naming: does the test slice appear in `napl status` as its own row
  (`napl/tests: fresh`), or as a facet of the module's row?
