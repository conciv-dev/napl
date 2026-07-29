# Prompt-authoring API gaps

Date: 2026-07-29

## Why this exists

The language's premise: an agent should be able to author or amend a `.napl`
prompt using **only** NAPL's own API (`napl q`, `napl prompt`, `napl status`,
`napl blame`, the LSP), never by grepping or reading raw source. This document
records every point during the module-name-relaxation task where that premise
broke: where I needed a fact to write the exact prompt and had to bypass the API
with `grep` / `awk` / a raw file read / an external tool. Each gap is a concrete
requirement for the API.

The task that surfaced these: relax module-name validation from the
generator-invented `[a-z][a-z0-9_]*` to any non-empty string, with reversible
safe encoding wherever a name becomes a path segment or record key, plus quoted
record serialization and a contract-version bump. To write that amendment I
needed to locate the authoring site, retrieve its exact prose, find every place
the name flows into paths/records, and understand the identity/contract impact.
The API gave me some of this; the rest I had to grep for.

## Gaps (each: what I needed, what I tried, why it fell short, the raw fallback, the missing API)

### G1. Reverse lookup: generated behavior/diagnostic string -> authoring prompt span

- **Needed:** where the `[a-z][a-z0-9_]*` rule is authored, given only the runtime
  diagnostic `module name "todo-app" is not [a-z][a-z0-9_]*`.
- **Tried:** `napl q | napl prompt` over the `napl` module sections.
- **Fell short:** the regex string exists only in generated code
  (`crates/napl/src/source.rs:86`); no prompt sentence contains it. The API cannot
  answer "which prompt span produced this generated line or this diagnostic
  string" from the CLI. The README advertises this as an LSP hover/blame feature,
  but there is no CLI/agent-callable form.
- **Fallback:** `grep -rn '\[a-z\]' crates/`.
- **Missing API:** `napl blame`/reverse-attribution addressable by a generated
  file:line **or** by a literal generated string, returning the authoring prompt
  span. Agent-callable, not editor-only.

### G2. Note -> exact prose span (sub-section addressability)

- **Needed:** the prose for "the portable path grammar and its collision-detecting
  normalization" so I could extend it for safe name encoding.
- **Tried:** `napl q '.modules[] | select(.name=="napl") | .sections[] |
  select(.note | test("portable path grammar|collision"))' | napl prompt`.
- **Fell short:** three distinct notes map to the same coarse line range
  `[183,205]`; `napl prompt` rendered the range's heading section ("The compile
  derivation") and not the sub-topic named by the note. A note is a summary label
  with no way to expand it to its own exact sentences.
- **Fallback:** `grep -niE 'normaliz|collision|portable' crates/napl/napl.napl`.
- **Missing API:** notes must be addressable to their exact prose span; querying a
  note returns the sentences that note summarizes, not the enclosing range.

### G3. Line-addressable prompt content retrieval

- **Needed:** the exact bytes of the paragraph to amend, to compute a precise edit.
- **Tried:** `napl prompt`, which returns prose tagged with `napl.napl:183-205`.
- **Fell short:** `napl prompt` renders reflowed prose for reading, not the exact
  editable bytes of a numbered span. There is no "give me the exact source bytes of
  section S / lines L" call, so an agent cannot splice an edit deterministically.
- **Fallback:** `awk 'NR>=140 && NR<=166'` on the raw file.
- **Missing API:** a byte-exact retrieval mode keyed by section or line range
  (the inverse of the edit the agent is about to make).

### G4. Data-flow / usage query: where a concept flows into paths and records

- **Needed:** every place a module name becomes a filesystem path segment or a
  serialized record key, to know the full safe-encoding surface.
- **Tried:** reasoning from `napl q` section notes.
- **Fell short:** no API answers "where does the module name flow into paths or
  record serialization." The dangerous sites were in generated code
  (`.napl/staging/{module}-{hash}`, `store/tmp/fix-{module}`, `mv-{module}`,
  recursively deleted) and were only found by an external reviewer reading the
  generated Rust, plus prose grep for `<module>.mapl`/`.yaml`.
- **Fallback:** Codex reading generated code; `grep` in `napl-store.napl`.
- **Missing API:** a usage/data-flow query for a named concept ("module name")
  across prompt prose and generated output, classifying each use (path segment,
  record key, serialized scalar, display).

### G5. Impact query: identity and contract consequences of a rule change

- **Needed:** to know that accepting new names changes compiler semantics and
  therefore requires a `CONTRACT_VERSION` bump (it participates in every `inputKey`).
- **Tried:** `napl q` surfaced `contractVersion` as an `inputKey` component and the
  Identity section prose via `napl prompt` (this part worked).
- **Fell short:** there is no query for "if I change frontmatter validation, which
  identity fields, inputKeys, and the contract version are affected, and what
  invalidates." I assembled the impact by reading prose (Identity section, the
  "recognition rides a CONTRACT_VERSION bump" sentence) and from Codex's review.
- **Fallback:** `grep -niE 'CONTRACT_VERSION|contractVersion'` + manual reading.
- **Missing API:** an impact/what-changes query over a proposed rule change,
  reporting affected identity components and whether a contract bump is mandated.

### G6. Conformance-case discovery by concept

- **Needed:** which conformance cases currently pin module-name validation (to know
  what goldens I must add or change).
- **Tried:** intended `napl q` over cases.
- **Fell short:** cases are reachable per module, but there is no "which cases pin
  behavior X / concept Y" query; I could not ask "cases covering module-name rules."
- **Fallback:** `grep -rn` in `conformance/`.
- **Missing API:** query conformance/`::: test` cases by the concept or behavior
  they pin, not just by owning module.

### G7. LSP is not agent-callable

- **Needed:** the mappings the LSP holds (hover sentence -> generated lines,
  reverse references, definition) are exactly what an agent needs to author a
  prompt, but they are only reachable from an editor.
- **Tried:** nothing CLI-accessible exists in this workflow.
- **Fell short:** the whole "prove the connection" layer (README) is editor-only.
  An agent building a prompt via "only our API" cannot reach it.
- **Fallback:** none; I did without.
- **Missing API:** an agent/CLI transport for LSP queries (hover, references,
  definition, code lens) over the mapping, returning structured results.

### G8. Prompt validation before generation

- **Needed:** after authoring an amendment, confirm the prompt is well-formed
  (frontmatter valid, directives parse, no dangling references) **before** running
  a generation.
- **Tried:** `napl status` reports module plans, but a "lint this edited prompt in
  place" pre-generation check was not obvious.
- **Fell short:** unclear whether an authored-but-uncommitted prompt edit can be
  validated without staging a candidate. (Issue #29 tracks `napl lint` as prompt-only.)
- **Missing API:** a dry validation of an edited prompt, pre-`add`.

## Generation-side gaps (Slice 1 regen)

These arose while regenerating code FROM the amended prompt (contract 3, the new
`## Module names` section), navigating the spec through the napl/LSP API only.

### GG1. The read API serves committed prompt content, not the working-tree edit being generated from

- **Needed:** the exact prose and the five `::: test` cases of the new
  `## Module names` section, plus the `CONTRACT_VERSION = 3` line, so I could
  byte-pin the behavior I am about to regenerate. The whole premise of the
  regen is that the working-tree prompt changed.
- **Tried:** `napl q '.modules[] | select(.name=="napl") | .sections[]' |
  napl prompt --allow-stale` (the workflow doc's step-2 recipe), plus
  `napl surface`, `napl show`, `napl diff`, `napl p`.
- **Fell short:** `napl q` enumerates only the committed doc: its section list
  tops out at the old contract-2 line ranges and contains no `## Module names`
  section, so the new section is not selectable. `napl prompt` renders the
  section's prose from the **committed blob** (each section object carries
  `head` = the committed head hash), so it printed `CONTRACT_VERSION = 2` and
  the pre-relaxation body even with `--allow-stale`. `napl status` DOES read the
  working tree (it computes the pending inputKey/sliceHash and flags the
  attribution stale), proving the machinery can see the edit for hashing, but no
  read/render command surfaces the working-tree prose. `napl diff`, `napl show`,
  `napl surface`, `napl p` do not take a prompt selector for this.
- **Fallback:** raw `Read` of `crates/napl/napl.napl` (lines 142, 160-163,
  189-248).
- **Missing API:** a working-tree mode for `napl prompt`/`napl q` (e.g.
  `--working-tree`) that renders the pending prompt prose and enumerates its
  sections and `::: test` cases, so an agent can read exactly the spec it is
  being asked to generate from without a raw file read.

## The through-line

To author a prompt with the API alone, an agent needs four capabilities the current
surface only partly provides: **locate** the authoring site for any behavior
(G1, G2), **retrieve** its exact editable content (G3), **understand** the blast
radius of a change across paths, records, identity, and conformance (G4, G5, G6),
and **validate** the edit before generating (G8) — with the LSP mapping reachable
programmatically throughout (G7). Closing these is what would let the
module-name amendment (and any future one) be written without a single `grep`.
