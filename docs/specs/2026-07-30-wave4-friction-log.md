# Wave 4 regen friction log (2026-07-30)

From the opus agent that built the wave 4 teaching amendment (first-add
whole map, ref contract teaching, live status, bare commit, human help,
check grammar). Battery 886 to 899. First wave executed WITH the wave 3
transport machinery; includes the measured verdict on it.

## The gc incident (severity: store-integrity, resolved)

Dogfooding `napl gc --apply` on this repo swept objects that historical
module states still reference: `reachable_from_head` marks each
historical transition's newState, receipt, and surface, but follows
outputTree, surfaceHash, and attribution edges only for states at the
current head. fsck reported 53 missing objects; blame on a real file
died store-integrity. The current head was fully intact throughout.
Recovery: the store is git-tracked, so `git restore .napl/store/objects`
returned all 2206 swept files; fsck healthy, blame replays. The agent
correctly did not hot-patch prompt-described behavior. AMENDMENT DUE:
gc reachability must be transitive over the whole event chain, fsck is
the definition of reachable; plus a pinned test that gc --apply on a
workspace with history leaves fsck healthy.

## Transport effectiveness, measured (the wave 3 bet, checked)

Refusal rates on this amendment: napl 32 of 56 claims refused, query 9
of 11, commands 2 of 3, agent 1 of 4. Verdict: transport makes
line-shift edits free, but a regeneration wave rewrites prompt sections
and the code under them, so most claims refuse and the largest module
still needed a complete hand-authored map. Transport alone does not cut
the heavy-wave tax; whole spellings (below) are what will.

## What actually worked

- `add --check` was the highest-value item built: run before every add,
  caught every refusal with zero writes, zero wasted staged records.
- Whole spellings retire the recurring cost: nearly every claim was
  already whole-file with a transcribed length, and the length was why
  code-side claims refused. Re-spelled `whole`, they can never refuse
  on the code side again. Expected to be the real wave 5 saving.
- The cold path is real: fresh workspace, init, check, `add --module`
  with no attribution flag, bare `commit`, status fresh. The staged
  whole map is authored by nobody and honestly coarse.

## Remaining friction

1. A prompt-side transport refusal abandons the code side: the refusal
   lists the RECORDED code range instead of evaluating and serving the
   transported one, so both endpoints must be re-derived by hand for
   fine-grained claims. Fix: per-side verdicts in the refusal, serve
   the surviving side's transported range.
2. Bare commit does not help modules sharing one crate: their ownership
   write keys are identical, so record two onward return write-conflict
   by construction and the sequencing falls back to hand order. Either
   bare commit re-stages and retries in-process, or the shared-crate
   write key sharpens.
3. Installed staged records are not swept on success: a later bare
   commit re-attempts them and reports base-output-changed noise.
   gc --apply is the workaround; sweep-on-success is the fix.
4. `napl q -r` appends a newline to a string already ending in one;
   naive diff against a file false-alarms.
5. Test retargets: three pre-existing tests encoded repealed contract
   (mandatory attribution, commit requiring --staged) and were
   retargeted, not deleted.

## Decided readings (now precedent)

- Whole claims are stored as the spelling `whole`, resolved to bounds
  by every reader against the bytes it serves, never frozen to numbers
  at commit.
- A whole-prompt claim is proven for every body block in the
  working-tree view.
- Piped help JSON is byte-stable as before; the worked example feeds
  only the human rendering.
- Module-name grammar (path metacharacters `/` `\`, names `.` `..`,
  bare `[`, empty-after-trim) is a check-time finding, not a parser
  change.
- `add <operand> --module` reads a directory operand as a candidate
  dir and a file operand as a working-tree path; multiple operands are
  always paths.
- The full ref contract attaches to every ref-payload refusal, not
  literally only the first.
