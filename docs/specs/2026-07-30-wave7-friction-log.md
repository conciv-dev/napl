# Wave 7 friction log

Module: `napl`. Six scope items, all teaching and honesty. Final cold-start batch.

## Decided readings

1. **Lint exit code owner.** The spec says a target scan carrying any finding
   exits 1 and the graph scope keeps its advisory exit. Two scopes run in one
   invocation, so the exit code needed one owner. Decided: the source-syntax
   findings count alone sets the exit code of a target lint; the graph findings
   never do. The roots refusal keeps exit 2, because a missing prerequisite is
   louder than a finding and the refusal path never had a findings list to
   judge. `--fix` starts from the source exit code and a failing fix outcome
   overrides it, which preserves the existing behaviour for the graph scope.

2. **Where the drifted-module list is computed.** The empty bare commit had to
   name drifted modules, and `status` already computes drift. Decided: read the
   drift straight off the committed output trees inside `staging.rs` rather than
   calling `porcelain::status`, so the empty commit needs no target argument and
   cannot disagree with the query surface (both use
   `attribution::code_drifted` over `flatten_tree`). An unreadable working file
   is not drift, exactly as `status` reads it.

3. **The `add` spelling in the capture-verb sequence.** The spec says the
   payload spells `napl add` for the module then `napl commit`. For a referenced
   apply the module is already resolved, so the payload spells
   `napl add --module <m>`. For a plain apply the module is resolved from the
   touched path through the prompt path or the placement root plus owned globs.
   Decided: a path several modules sharing one crate all match resolves to no
   module, and the payload then spells the path form `napl add <path>`, which is
   the form `add` itself uses to disambiguate. Naming one of several would have
   been a guess.

4. **Whole-spelled affirmations.** All 28 refused claims had a transported
   whole-file code side and a specific prompt range. The affirmation map spells
   every code endpoint `lines: whole`, which is what the recorded map already
   held, so no line count was transcribed by hand on the code side.

## Issues overcome manually

1. **`napl` on `PATH` is a stale build.** The globally installed `napl` still
   carried the wave-6 binary, so the first `napl add` returned the pre-amendment
   refusal wording and no `index` or `note` on the listed claims, which read at
   first as the new code not working. Every subsequent toolchain call used
   `./target/debug/napl` explicitly. Worth noting for wave-8: nothing in the
   workflow warns that the binary answering your queries is older than the
   source you just committed.

2. **Prompt ranges had to be re-derived by hand.** The transport refused 28
   claims for one reason only: the amendment rewrote prose inside three prompt
   sections, and none of the three section-end coordinates could be proven
   through the diff. The refusal listing names the observed bound and the
   surviving range, but the surviving range reported was the same `[632, 845]`
   for all three claims, which is not the mapping any of them needed. The new
   boundaries were derived instead from the heading positions: `napl q` serves
   the COMMITTED outline (headings at body lines 537, 992, 1181, 1501), the
   working `napl.napl` carries headings at file lines 542, 1017, 1216, 1558, and
   the body is the file minus its five frontmatter lines, giving new boundaries
   537, 1012, 1211, 1553. The three refused ranges therefore shifted
   `[537,991] -> [537,1011]`, `[992,1180] -> [1012,1210]`,
   `[1181,1500] -> [1211,1552]`, with a total growth of 52 lines matching the
   body line counts (1535 -> 1587) exactly.

   This is the one genuinely manual step of the wave. A section-boundary claim
   whose heading text is unchanged is provable by anchor, not only by diff, and
   the transport does not try. That is a missing capability, not a broken
   record, so it was worked around rather than patched.

3. **Two test-harness papercuts.** `napl write` reads its content from stdin and
   has no `--content` flag, so `wave7.rs` needed a piped-stdin driver alongside
   the null-stdin one every other wave file uses. And `--ref` directions are
   `code_to_prompt` / `prompt_to_code`; the refusal answered with the whole
   contract at once, which is exactly what that law promises, so this cost one
   run and no searching.

## Did the wave-6 self-affirming refs remove map work?

No, not on this wave, and the reason is instructive rather than a fault.

Self-affirmation only fires for claims recorded by a capture verb, whose entries
carry the content hash of both endpoints. Every one of this wave's code edits was
made with a plain editor, not `napl edit --ref`, so the module's recorded map held
zero self-affirming entries and `affirmedFromReferenceRecord` was `0` on the first
refusal. All 28 refusals were then affirmed by hand.

The deeper point is that self-affirmation would not have helped even if every edit
had gone through `napl edit --ref`. All 28 claims transported cleanly on the code
side and refused on the prompt side, because what actually moved was the prompt
body, not the code. The 52 lines of new spec prose invalidated section-boundary
coordinates for every file governed by those three sections, whether or not the
file itself was touched: 28 claims refused across 22 files, while only 6 source
files were edited. Self-affirming refs answer "are these code bytes still the ones
the reference named"; they say nothing about where a prompt section now ends.

For wave 8: the leverage is not more references. It is a transport that can prove
a prompt-side range through an unchanged heading anchor, which would have reduced
this wave's manual work from 28 affirmations to zero.

## Verification

- `cargo test --workspace`: 937 passed, 0 failed (930 before, plus 7 new pinned
  tests in `crates/napl/tests/wave7.rs`).
- `napl status rust`: six modules, all attribution fresh, all `drift: false`,
  `staleReferences: 0`, `pending: []`.
- `napl diff rust`: empty patch.
- `napl fsck`: healthy, no findings. Staging directory empty.
- `CONTRACT_VERSION`: 4, unchanged.
- Heads: `987584cd` before, `ea26a080` after the `napl` commit, `9ca97ad2` final.

`agent`, `commands` and `query` were already pending on arrival and were
re-keyed again by this wave's surface move. They were landed in one bare commit
after `napl`, which needed no affirmation map at all: both later records
returned a self-inflicted conflict against the head the first one moved and the
bare commit re-derived and retried each once, exactly as the decision table
already defines. That path is the one wave-7 item 2 now teaches when there is
nothing staged, and the empty bare commit at the end of the wave answered:

    {"detail":"zero records were staged and no module carries working-tree
    drift, so there was nothing to install","driftedModules":[],"installed":0,
    "order":[],"outcomes":[],"stagedRecords":0}
