# Wave 3 regen friction log (2026-07-30)

From the opus agent that built the attribution transport, working-tree
add forms, honest status, and query additions. Test battery 864 to 886.
Numbered as reported; feeds the next amendment alongside the wave 2 log.

## Structural (will recur every wave)

1. A new source file cannot exist without hand-writing the lib.rs
   projection line: lib.rs is projection-owned and recomputed only at
   commit, but the crate does not compile, test, or stage without the
   `pub mod` line existing first. Circular: the projection needed to
   reach the commit that writes the projection. Verified the hand
   written line matched the derived one byte-identically. Wanted:
   `add` materializes projections for the staged member set, or a
   projection verb.

2. No working-tree add form can stage a new file in a shared crate:
   four prompts share `crates/napl/src/**`, so globs cannot own a
   not-yet-committed path, and `--module napl` excludes it. Fell back
   to the candidate-dir form for the very module the wave was about.
   Wanted: `napl add <path> --module <m>`, the path form with an
   explicit module.

3. Attribution ranges for rewritten regions are still hand-derived:
   transport removed 27 of 55 claims of work, the remaining 28 needed
   prompt ranges no tool serves. Outline gives heading starts; section
   ends and paragraph boundaries needed grepping. Wanted:
   `napl locate <text>` or a pending-body read with normalized line
   numbers.

4. Whole-file code claims mean re-typing line counts the tool already
   knows for every staged blob. Wanted: a whole-file claim spelling
   that needs no number.

5. Reading a committed prompt body takes three chained plumbing calls
   (q for baseStateKey, show for the promptHash, cat-file for bytes).
   The document serves the pending outline but never committed bytes.

## Workflow

6. Self-hosting gap: `napl q -r` was needed to build `napl q -r`; every
   inspection went through python3 until the feature existed.

7. Multi-record add has no multi-record commit: `records: [...]` from
   one add, then hand-looped `commit --staged` per record, hitting the
   predicted write-conflict and retrying by hand. Wanted: commit reads
   the add payload or a `--staged-all`.

8. `CompilerError` carried only a detail string; a refusal naming 28
   claims with observed bounds had nowhere structured to go until a
   `data: Option<Value>` field was added.

9. Sub-file range claims re-cost on every structural refactor
   (staging.rs 276 to 726 lines split its one sub-range claim);
   whole-file claims survive. Precision has a recurring price.

10. No dry-run add: the transport verdict is only learnable by running
    add, which writes a staged record even when refusing. Wanted:
    `napl add --check`.

11. Staged-record litter is "safely deletable" by contract but agents
    are barred from hand-editing `.napl/`; the two rules disagree.
    Wanted: `napl gc --staging`. (Resolved this session by hand at the
    orchestrator level.)

## Decisions taken (chosen readings, now precedent)

- Insertion inside an attributed range refuses as range-split, never
  widens: widening would assert ownership of new lines, which is
  inference.
- A block the diff proves surviving contiguously transports even when
  moved; region-rewritten fires only when old lines genuinely do not
  survive.
- Path ownership resolves through the committed output manifest
  (unique by invariant), falling back to globs only for uncommitted
  paths with exactly one glob match; the error message lists globs.
- `--module` whole-tree form stages committed files plus unclaimed
  glob-matching working-tree files that no other module owns.
- Affirmations layer positionally when the entry count equals the
  refusal count; any other count reads as a complete map.
- Working-tree association is transport-proven containment; unproven
  claims anchor at the last surviving line before them with
  `associationUnproven: true`, `files: []`.
- FlagSpec gained an optional short spelling for `-r`; clustering
  stays refused as undeclared.
- The prerequisite sequence's add step now reads
  `napl add --module <name>`.

## Also

The porcelain purity gate now keys on `process::Command` type paths
instead of the bare `Command::new` substring, with a test proving it
catches every real spelling and ignores `clap::Command`; the
`type Grammar` alias hack is gone.
