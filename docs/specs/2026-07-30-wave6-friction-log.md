# Wave 6 friction log

Regen of module `napl` against the amended `crates/napl/napl.napl` (commit 9bf31ac),
landed through the guarded store path on branch `relax-module-name-nonempty`.

Every entry below is something the language made me fight, do by hand, or decide
in the absence of a decision. Decided readings are marked and are binding until
the prompt says otherwise.

## 1. The refusal listing carries no claim index, so affirmations are positional by luck

`layer_affirmations` matches supplied affirmation entries to listed claims by
position: `supplied.entries[i]` affirms `outcome.refusals[i]`. But
`ClaimRefusal::as_json` does not serve `index`. The contract that an author must
satisfy ("one entry per listed claim, in the order they were listed") is therefore
only satisfiable by trusting that the JSON array order equals the internal refusal
order. It does, but nothing in the payload says so and nothing would catch a
future reordering.

Manual work this cost: I wrote a script that reads `listedClaims` in array order
and emits 29 entries in the same order, with no way to assert the pairing.

Proposed language fix: serve `index` (and ideally an opaque `claimId`) on each
listed claim, and have `layer_affirmations` match by it rather than by position.

## 2. The refusal listing drops the note, so affirming loses the record's prose

A listed claim carries `file`, `promptLines`, `lines`, both endpoint verdicts, and
the observed bound. It does not carry the claim's `note`. An affirmation entry,
however, replaces the whole entry, note included. So affirming 29 claims without
losing 29 notes required going around the refusal entirely and reading the notes
back out of `napl q '.modules[]|select(.name=="napl")|.sections'`, then joining on
`(file, promptLines)`.

Proposed language fix: put `note` on the listed claim, or make an affirmation
entry that omits `note` inherit the recorded one instead of blanking it.

## 3. Section-boundary remapping after a prompt amendment is entirely manual

All 29 refusals were prompt-side `region-rewritten` over four spec sections whose
line spans moved when the spec grew. The observed bound reports a `survivingRange`
inside the new body, but nothing offers "the heading that used to start at line
515 now starts at 537". I computed the new spans by hand from the `##` headings in
the prompt file and remapped four old spans to four new ones.

Decided reading: a claim whose recorded prompt range was exactly one `##` section
is affirmed at that section's new span. This keeps section-level precision instead
of collapsing 29 claims to `promptLines: whole`, which the brief would have
allowed.

Proposed language fix: a heading-anchored transport. When a refused prompt range
starts at a heading line and ends before the next heading, and exactly one heading
with the same text exists in the pending body, the transport can prove the move.

## 4. `add --check` had no way to report a refusal's verdict list

The amended spec says the check verdict "enumerates the validations that ran (…the
parse gate…)" and also that check "refuses unparseable files". Those two are in
tension in the existing code path: a refusal returns `Err`, and the `--check`
payload with `validations`/`notJudged` is only built on the success path.

Decided reading: the parse-gate refusal carries `validations` and `notJudged` in
its structured payload, so a refused check enumerates exactly what a passing check
would have enumerated, plus the gate that stopped it. The old pinned test
("code validity not judged") was rewritten accordingly; `notJudged` is now
`everything past syntax` rather than `target-language validity`, because syntax IS
now judged.

## 5. `napl lint <target-name>` is spelled the same for two different questions

The spec gives one invocation two jobs: the graph analyses, which refuse loudly
without a `roots` declaration, and the source-language scan, which "needs no
roots". A single `findings` array cannot honestly serve both, and the pinned
roots-refusal test requires `findings` to be absent while the pinned source-scan
test requires findings to exist without roots.

Decided reading: one payload, two named scopes.

- `scope: "graph"` and the existing `findings` array stay exactly where they were.
- `sourceSyntax: {scope: "source syntax", rootsRequired: false, filesScanned, findings}`
  is a sibling block that is always computed and always served, including inside
  the roots refusal on stderr.
- `scopes: ["graph", "source syntax"]` names both on the report.

This satisfies "every lint payload names the scope it judged" literally, keeps the
roots refusal intact, and never discards the scan the refusal did not need.

## 6. Freshness had to become hash-first in three seats, not one

"Freshness reads those hashes first" touches `status`, `status --module`, and the
LSP's diagnostic publication. These were three call sites over two derivations
(`porcelain::both_ends` and `lsp::document_diagnostics`), and the spec's own law
("status can never read clean while the query surface reads stale") only holds if
both are changed together. They are, but the duplication is real: the rule is
written twice.

Proposed language fix: one `reference_freshness(entry, working_bytes, pending_body,
record_stale, code_drift)` in `attribution`, called by both.

## 7. `both_ends` needed the pending prompt body it did not have

Hash-first freshness compares the recorded `promptHash` against the *pending*
normalized body, which `both_ends` never received: it took a `ModuleState` and the
store. I threaded a `pending_body: &str` parameter in from both callers. Not
friction so much as a note that the signature is now workspace-and-source aware.

## 8. Commit's parse gate is unreachable through the CLI without forging a receipt

Proving "commit re-runs the gate on recompute" end to end is hard, because the
tree-hash guard on the receipt catches a tampered candidate first and answers
`invalid-receipt`. The pinned test allows `[invalid_candidate, store_integrity]`,
so the honest CLI-only answer would have been neither.

Decided reading: the test re-keys the staged receipt's `candidateTreeHash` and
`outputManifest` to the tampered bytes (using the public `candidate::ingest`), so
the tree-hash guard is satisfied and the gate is genuinely the thing left
standing. It answers `invalid-candidate` naming the file and line.

## 9. The strict map reader had to stay lenient about unknown top-level keys

`parse_detailed` was first written to reject any top-level key the reader does not
know, which located errors nicely and immediately broke seven LSP tests: their
attribution fixture carries a producer-supplied `generatedBy:` block beside the
map. Records in the wild carry blocks this reader does not own.

Decided reading: unknown top-level keys and their indented children are ignored,
exactly as before. Located errors come from constructs inside `entries`: an
unclosed flow sequence, a field that is not `key: value`, a sequence item under no
key, an entry that resolves to nothing, and an `entries:` sequence that yields no
entry (located at the `entries:` line).

## 10. `refusal_json()` changed arity, which is a test-visible seam

`lint::refusal_json` now takes the source scan to embed. `crates/napl/tests/
porcelain_e2e.rs` calls it directly, so a hand-maintained test had to change with
a library signature. Worth noting that the tests seam reaches into library
functions and not only the binary.

## 11. Whole-file code endpoints made the self-affirmation test hard to write honestly

The default first-add map claims every file `whole`, and a whole code endpoint
transports by construction. So a workspace committed with the default map never
produces a code-side refusal, and a test written against it would pass whether or
not self-affirmation exists. The wave-6 test fixtures therefore commit a *narrow*
map (`lines: [1, 3]`) so a rewrite of those lines genuinely refuses, and a `law`-only
map for the freshness case so the only reference a code edit can touch is the one a
verb recorded.

Decided reading for self-affirmation: a refused claim is affirmed when some entry
in the same record carries both endpoint hashes, names the same file, its hashes
still match the staged bytes and the pending body, and its recorded code range
overlaps the refused claim's. The claim keeps its recorded coordinates, which the
matching hashes prove are coordinates in these exact bytes. A reference whose
hashes moved affirms nothing and the claim stays listed, with
`affirmedFromReferenceRecord: 0` in the refusal payload.

## 12. Adding a structured contract to help without touching other modules' files

`help add` must serve the attribution map contract. The obvious implementation is a
new field on `CommandSpec`, but `CommandSpec` literals live in `query.rs`,
`agent.rs`, and `init.rs`, which belong to modules `query`, `agent`, and `napl`'s
siblings. Changing the struct would have forced those modules into this wave.

Decided reading: a `command_contracts(name)` lookup inside `cli.rs` maps `add` to
the map contract and `edit`/`write` to the ref contract. Contained in one module's
files, and both help renderings derive from it so they cannot disagree.

Proposed language fix: if more commands grow contracts, the field belongs on
`CommandSpec` and the wave should be planned to include every crate module.

## 13. Pending modules after a napl-surface change

Landing `napl` moved its recorded surface, which re-keyed `agent`, `commands`, and
`query` (they pin its `surfaceHash`). Their prompts and code were untouched, so
`add --module` + bare `commit` cleared them; two of the three retried once against
the head the previous record moved, exactly as the bare-commit contract promises.
This is expected, not friction, but it means a napl-surface amendment always costs
three extra no-op regens.

## What landed

- Battery 913 green before, 927 green after (14 new cases in
  `crates/napl/tests/wave6.rs`, one pre-existing case rewritten in
  `crates/napl/tests/amendment.rs`, one signature update in
  `crates/napl/tests/porcelain_e2e.rs`).
- Two store transitions: module `napl` alone, then `agent`/`commands`/`query` in
  one bare commit.
- End state: `pending: []`, six modules attribution fresh, drift false, zero stale
  references, `napl diff rust` empty, `napl fsck` healthy, staging empty,
  `CONTRACT_VERSION` unchanged at 4.

---

# Addendum: the empty-placement-root defect (codex cold-start audit v6)

## The defect

In a workspace whose prompt sits beside `.napl` the placement root is the EMPTY
workspace-relative path. `surface.rs` resolved "the files the target claims as
source" by interpolating a separator:

    let src_root = format!("{}/{}/", root, target.source_dir);

With `root == ""` that is `/src/`, an absolute-looking prefix no
workspace-relative path ever starts with. Three seats shared the mistake, two of
them wave-6 code and one of them older:

- `parse_gate` matched no file, so `add --module tiny --check` over a `src/tiny.rs`
  containing exactly `pub fn {` answered `would-stage` with the parse gate listed
  as `judged: true`. The gate did not judge; it found nothing to judge and said
  nothing about that. `add` staged it and `commit` installed it.
- `is_target_source`, and through it `source_syntax_scan`, matched no file, so
  `napl lint rust` reported `filesScanned: 0` with a committed module present.
- `collect_sources`, the surface extractor, had carried the same interpolation
  since before this wave: a root-placed module's public API extracted as the empty
  surface rather than as its items.

This is the wave-1 empty-placement-root glob bug repeated in a new file. The
repo's six modules all live under `crates/<name>/`, so nothing in the 927-test
battery ever passed an empty root to any of the three.

## Root cause

A raw `format!` where the canonical path grammar's `paths::join_root` was
required. `join_root` exists precisely because the empty root is legal and every
join against it must produce a clean relative path, never a fabricated leading
separator. The prompt says so in the Layout section; the code did not.

The deeper cause is that the prefix was computed three times in three functions
rather than once. Two of the copies were mine, written this wave by pattern-
matching the third.

## The fix

One private `surface::source_prefix(target, root)` that joins through
`paths::join_root`, and all three seats now call it: `collect_sources`,
`parse_gate` (through `is_target_source`), and `is_target_source` itself. The
extractor and the gate are now provably reading the same file set, which is what
the prompt already claimed when it said the gate is "judged by the same grammar
the surface extractor uses".

Behavior change worth flagging: a root-placed module's recorded surface now
carries its items instead of being empty. No module in this repo is root-placed,
so no recorded surface moved and no dependent re-keyed. A workspace that HAD a
root-placed committed module would see its `surfaceHash` change on the next
commit, correctly.

## What proves it

Three new real-binary cases in `crates/napl/tests/wave6.rs`, all of which fail
against the old prefix:

- `the_parse_gate_judges_a_root_level_workspaces_source_files` — `add --check` and
  `add` both refuse `pub fn {` in a fresh root-level workspace, naming
  `src/tiny.rs` line 1 and the malformed region, and asserting the named path
  carries no fabricated leading separator; nothing stages.
- `the_source_scan_reads_a_root_level_workspaces_files` — `napl lint rust` scans a
  nonzero file count with a committed root-level module, answers zero findings
  clean, and reports exactly one finding naming file and first error line when the
  file is broken.
- `extraction_resolves_source_files_at_the_empty_placement_root` — the extractor
  records `tiny::add_one` at the empty root, and `is_target_source` accepts
  `src/tiny.rs` while rejecting `/src/tiny.rs`.

## Standing lesson

Any new code that asks "is this path one the target owns/claims/scans" must go
through the path grammar, and the battery needs a root-placement fixture for each
such question. The two pinned root-level cases the prompt already carries
(`a root-level prompt places at the workspace root and its module commits`, and
the root-level plan case) covered placement and globs but not source-file
resolution, which is why this class recurred.

## Counts after the fix

Battery 927 -> 930 green. One further store transition for module `napl` alone
(head `06e3f065` -> `987584cd`); `napl`'s public surface did not move, so
`agent`, `commands`, and `query` did not re-key. `pending: []`, six modules
attribution fresh, drift false, zero stale references, `napl diff rust` empty,
`napl fsck` healthy, staging empty, `CONTRACT_VERSION` 4.
