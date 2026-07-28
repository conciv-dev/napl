# Toolchain-proposed attribution

Date: 2026-07-28. Status: deferred by the maintainer, not scheduled. Own
slice, unrelated to test directives.

Problem: every commit requires a fresh attribution map and the agent authors
it by hand, re-deriving mostly-unchanged line ranges after every edit. Heavy,
error-prone, and the toolchain already knows most of the answer.

Direction: the toolchain proposes the map, the agent verifies — a staging
flow analogous to git add -p. Diff the candidate against the base output
tree; carry forward entries whose spans are untouched; shift line ranges
mechanically for pure insertions and deletions above or below a span;
surface only genuinely changed spans for the agent to attribute. The commit
validates the final map exactly as it does today; the proposal changes who
does the clerical work, never what the validator accepts.

Open questions for the design round: proposal output shape (a draft map file
beside the receipt?), how prompt-side edits shift prompt ranges (same
mechanics, body-normalized lines), interaction with napl mv's prefix
remapping, and whether verification is a flag on commit or a separate review
step.
