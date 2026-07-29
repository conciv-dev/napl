# Pivot: bidirectional references, best-effort sync, the squiggly as the product

Date: 2026-07-29
Status: product redefinition, decided by the user in session. Supersedes the
framing of `2026-07-29-napl-edit-write-idea.md` and re-scopes
`2026-07-29-napl-edit-write-plan.md`. The Phase 1-3 artifacts (attribution
claim, oracle integrity, conflict protocol, spikes S11-S13) are retained as the
optional lint and audit tier, not the write path.

## The model

There is no single source of truth. The markdown prompt and the source are both
truth, both editable by human or LLM, kept in relation on a best-effort basis
with auto-recovery. This matches the language's existing observational
philosophy: status observes, diff shows drift, restore heals, staleness marks
honestly, nothing polices.

Consequences, decided explicitly:

- A hand edit to generated source is legal and tracked, an edit from the src
  side, not a violation. Drift is a normal state absorbed by references and
  recovery. This reverses the idea note's structural-enforcement premise
  deliberately.
- The guarded add/commit path and the store keep every current guarantee.
  The edit tools are a lighter deterministic capture layer feeding the same
  store, not a replacement for the guard.

## The tools

`napl edit` / `napl write` with the Claude Code Edit/Write signatures. Fully
deterministic, no model in the loop. Per edit they:

- record a reference when the edit relates to a prompt line, in either
  direction, markdown line to code lines or code line to markdown sentence;
- validate the reference referentially only: the line exists, the path is
  inside the right placement; never semantically;
- stamp provenance metadata: model identity, cost, timestamp, tool version,
  riding the existing usage-envelope seam so `napl cost` prices edits the same
  way it prices generations;
- mark affected existing references stale, never repair them.

## The LSP is the surface

Once a reference connects a sentence and code, any change to either side marks
the link stale, and the LSP publishes diagnostics: a squiggly on both ends, the
sentence whose code moved and the code whose sentence changed. Sync debt is
visible where you edit, like type errors for documentation. Resolving is a
human or LLM re-affirming or re-pointing the reference through the tools.
Hover states exactly what is known: recorded at edit time by model X,
referentially valid, fresh or stale, nothing more.

Existing machinery this rides on: staleness recording, the attribution
document, hover/definition/references in both directions, stale-served-as-stale.
New machinery: diagnostics publication from staleness facts, and the capture
tools above. All deterministic.

## The lint tier

Everything semantic from Phases 1-3 survives as opt-in lint an LLM or human
runs when they want, advisory, never a gate, price visible:

- witness check: a referenced edit has a test that fails before and passes
  after (the cheap trust upgrade);
- contradiction screen: layer A deterministic witness disagreement, layer B
  advisory LLM sampling;
- capture quality: condition preservation, removal-as-deletion, single-source
  placement;
- causal audit: the S11 remove-and-regenerate check, the expensive gold stamp,
  run per claim on demand with its cost quoted first.

## What this dissolves

The economics problem: nothing on the write path regenerates anything. The
scale cliff: the write path never depends on ablation discriminating at 600
lines; that only bounds the optional audit. The oracle-capture surface shrinks
to the audit tier. Model-version drift stops threatening the core: recorded
provenance is a historical fact that no model upgrade can invalidate.

## What this honestly gives up

References are claims with provenance and freshness, not verified semantics. A
model or human can record a wrong reference and, until someone runs lint or a
reader notices, hover shows it. The product says so in its own vocabulary
instead of implying more. This is the accepted trade: honesty over guarantee,
visibility over enforcement.
