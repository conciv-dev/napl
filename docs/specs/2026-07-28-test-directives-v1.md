# Test directives and the query pipeline

Date: 2026-07-28. Status: design approved by the maintainer after
collaborative brainstorming; supersedes every earlier revision of this
document. Implements conciv-dev/napl#13 mapped onto the commit-based
toolchain, plus the query surface that motivated it.

Maintainer amendment recorded: implemented now, on branch
single-crate-compiler, ahead of the AST/docs feature the 2026-07-25 parent
plan sequenced it after. The parent's deferred phases (LLM derivation,
sanctioning, rendered native tests, strict frontmatter flip) stay deferred
and consume this design's data unchanged: cases live in the prompt, the
document is a projection, nothing here mints committed state they would
inherit.

## Principles

The prompt is the prompt: prose carries meaning, `::: test` blocks pin exact
corners next to the sentences they sharpen. The language answers questions
through ONE query surface with jq semantics over ONE canonical document, and
builds agent context through ONE prompt-builder command. No new record
types, no corpus concept, no per-noun subcommands. Everything below is
computed at query time from committed state; determinism follows from the
inputs being committed bytes (P1 holds: no model, no clock, no network).

## 1. `::: test` body directives

Grammar, `directiveVersion: 1`:

- Opener: a line exactly `::: test`. Closer: a line exactly `:::`. No
  nesting.
- Content is an exact value grammar (the module prompt pins the full
  production rules; summary): one mapping whose keys are `name` (required,
  non-empty, single-line), `given` (optional, mapping), `expect`
  (required, mapping). Block mappings/sequences indent by exactly two
  spaces; flow forms (`{}`, `[]`) allowed. Strings are double-quoted with
  JSON escapes, or plain (ended by structural characters `:,{}[]#` or
  end of line, no leading/trailing space). Numbers are JSON number
  syntax. `true`/`false`/`null` keywords; every other plain scalar is a
  string. No comments, no duplicate mapping keys (error), no anchors,
  aliases, tags, block scalars, multiline scalars, multi-document
  markers, octal/hex, timestamps, or merge keys — a case needing prose
  belongs in prose. The grammar maps 1:1 onto canonical JSON; two
  binaries cannot disagree on a value. Diagnostic precedence as listed
  below, all naming the exact body line.
- Diagnostics (compile errors naming the body line, in precedence order):
  unclosed block, unknown directive name, nested opener, YAML outside the
  restricted subset, missing or empty name, missing expect, duplicate case
  name within the module across both positions after NFC normalization and
  whitespace trim.
- Directive blocks are body text: they count in normalized body lines and
  attribution ranges may cover them. Markdown inside case values is inert
  data.
- Frontmatter `tests:` remains legal. A module may carry both positions;
  the case set is their union; duplicate names error.

`test` is the first reserved directive name; the namespace belongs to the
language (parent plan). Unknown `::: <word>` openers error rather than pass
as prose, so future directives are non-breaking.

## 2. The canonical document

`napl q` evaluates expressions against one JSON value, `docVersion: 1`,
built from committed records (store HEAD, module states, attribution,
receipts, surfaces, prompt bytes):

```
{
  "docVersion": 1,
  "head": "<snapshot hash>",
  "modules": [
    {
      "name", "promptPath", "deps", "targets", "surfaceHash",
      "pending": bool,
      "attribution": { "status": "fresh" | "stale" | "absent" },
      "sections": [
        {
          "module", "promptPath",          // self-contained ref: survives jq selection
          "lines": [start, end],          // body-normalized, 1-based, inclusive
          "note",
          "law": bool,                     // entry owns no file
          "files": [ { "path", "lines": [start, end] } ],
          "cases": [ { "name", "given", "expect", "lines": [start, end] } ]
        }
      ],
      "frontmatterCases": [ { "name", "given", "expect" } ],
      "files": [ "<owned output paths>" ]
    }
  ],
  "history": [
    { "transition", "module", "target", "receipt", "outcome",
      "usage": { "model", "input", "output", "cacheRead" } | null }
  ],
  "state": { ... }                          // per-module identity block, as q state today
}
```

- Sections ARE attribution entries. A directive case nests under the
  section whose range contains its block (any-intersection; a case
  intersecting no entry sits in a synthetic section with `files: []`).
  Frontmatter cases have no body position and sit at module level until
  migrated.
- No prose text anywhere in the document: sections are refs. Text
  materialization is `napl prompt`'s job.
- `usage` comes from the receipt's validated evidence when `--usage` was
  supplied at draft time, else null. Absent telemetry is null, never zero.
- Canonical serialization: sorted keys and TOTAL ordering for every array
  (modules by name; sections by start line then end line; files and cases
  by path/name; history by transition sequence with the transition hash as
  tiebreaker). No absolute paths anywhere in the document — `promptPath`
  and file paths are workspace-relative — so the same committed state
  yields the same document bytes on any machine.
- Refs are snapshot-bound and self-contained: every section AND every
  file-reference object carries `head`, `module`, and `promptPath`, so any
  jq selection pipes into `napl prompt` without reconstruction. `head` is
  the store snapshot hash; `napl prompt` materializes bytes from THAT
  snapshot's content-addressed blobs (committed prompts and committed
  module outputs are the only eligible paths), so a
  q-then-commit-then-prompt pipeline cannot skew. A `{path, lines}` ref
  maps to its module through the snapshot's output manifests; owned globs
  are disjoint by commit invariant, so ownership is unique (an overlap is
  an fsck finding, not a prompt-time guess). Absent path or unavailable
  snapshot: error naming the ref's input line.
- Stale attribution keeps the cases, loses the pairing: a stale module's
  sections still carry their directive cases (they come from prompt bytes,
  not attribution), but the module carries `attribution.status: "stale"`
  and each section `associationStale: true` — the section-to-file pairing
  was computed against a prompt that has since changed and cannot be
  trusted; the case data itself can.

## 3. `napl q '<expr>'`

The only query surface, shaped exactly like jq: `napl q '<expr>' [input]`
where no input means the canonical document, `-` means stdin, and a path
means that JSON file. Piping any command's canonical JSON back through an
expression works by construction (`napl status | napl q '.pending' -`).
The expression is real jq, evaluated by an embedded engine — the jaq
crate, version pinned in Cargo.lock, upgraded only through a normal
committed change — against the selected input. Impure builtins
are disabled (`env`, `$ENV`, `now`, `input`, `inputs`, `debug`, `stderr`,
`input_line_number`, and any I/O or randomness): the expression is a pure
function of the input (P1).

Argv grammar, pinned (jq-style positionals; no shorthand for identity over
a file or stdin — write `'.'` explicitly; `--` supported before paths
starting with `-`; more than one input is a usage error):

```
napl q                  # identity over canonical document
napl q '<expr>'         # expression over canonical document
napl q '<expr>' -       # expression over stdin
napl q '<expr>' <file>  # expression over a JSON file
```

Process boundary, pinned: input is one JSON value or a stream of values
(JSONL), the expression applied per value exactly as jq does; each result
value canonically serialized, one per line; an empty result stream is exit
0 with no output. Errors are canonical JSON on stderr with pinned exit
codes: 2 usage, 3 expression parse, 4 input parse, 5 runtime or type
error; a compiled-in output byte ceiling surfaces as `resource-limit`,
the existing outcome class, while recursion depth is bounded by the
embedded engine's own evaluation stack rather than a compiled-in
constant, and an expression exceeding it aborts rather than returning
wrong data.

Replaced and deleted in this slice: `napl q modules|history|surface|
attribution|state` positional spellings. Marked for deletion once
expressions cover them in practice: `napl cost` (usage is in the document),
with `blame`, `log`, `show` candidates later. One document, everything
queryable.

Record-state behavior: the document is honest rather than protective —
stale attribution appears as `status: "stale"` with sections served; absent
appears as `sections: []`. Corrupt or newer-schema records are a hard error
with a pinned message and nonzero exit, for both `q` and `prompt`.

Examples that replace bespoke API:

```
napl q '.modules[].name'
napl q '.modules[] | select(.name=="napl") | .sections[] | select(.law)'
napl q '.modules[].sections[] | select(.files[]?.path == "crates/napl/src/version.rs")'
napl q '[.history[].usage | select(.) | .output] | add'
napl q '.modules[] | {name, cases: [.sections[].cases[], .frontmatterCases[]] | length}'
```

## 4. `napl prompt` (alias `napl p`)

The prompt builder. Reads refs from stdin — the objects a `napl q` stage
selected — and emits markdown built from committed state:

- Any object carrying `{path, lines}` or `{promptPath, lines}`
  materializes its text: prompt refs yield spec prose, generated-file refs
  yield code. Section objects are self-contained (they carry module and
  promptPath), so any jq selection of them pipes straight in. One
  resolver, both directions.
- Every chunk gets a provenance header: `<path>:<start>-<end>` plus the
  module and note when known. Cases render as fenced blocks after their
  section's prose.
- Law inclusion by default: the owning modules' `law: true` sections are
  appended even when not selected, under a separate header. `--no-laws`
  opts out. Curated context without cross-cutting invariants trains the
  consumer to violate them; the prompt builder exists to make the safe
  thing the default thing.
- Strict stdin contract: typed-ref JSONL only — one JSON object per line,
  each carrying `head` plus `{path, lines}` or `{promptPath, lines}`;
  extra fields are ignored, but a line that is an array, scalar, `null`,
  carries both path kinds, or has a non-integer/zero/reversed/
  out-of-range line range is an error naming the input line number, never
  a silent skip. Empty stdin is an error ("nothing selected"). Duplicate
  refs (same canonical identity: head, path, range) are emitted once;
  input order is preserved otherwise. Refs across multiple heads error.
- Law closure: the law sections of every module a ref touches, own module
  only (dependency laws are the dependency's business), deduplicated,
  ordered (module, range), under one trailing header. Case data renders
  as canonical JSON code blocks with dynamically sized fences, immune to
  backticks in values.
- Refs into a module whose attribution is stale refuse by default with
  that module's fix directive; `--allow-stale` proceeds and stamps
  `stale` into the affected provenance headers.
- Reads committed state at the refs' snapshot only, never the working
  tree.

The canonical agent flow:

```
napl q '.modules[].sections[] | select(.files[]?.path == "crates/napl/src/version.rs")' | napl prompt
```

yields the exact specification prose, pinned cases, and standing laws for
that file — the context an agent needs to change it, and nothing else.

## 5. The command surface, first principles

How the language is used: a human or LLM writes a `.napl` file; an LLM
executes it into source; an LLM changes source and updates the `.napl`
from it. Everything else is support. The LLM-facing loop is exactly four
verbs plus a narrator:

- `napl q` — ask (committed truth, or any piped JSON).
- `napl prompt` — build context from what q selected.
- `napl add <candidate> --attribution <map> [--usage <f>]` — stage:
  validate the candidate against the module's slice, attach evidence,
  record the staged state. This RENAMES AND REPLACES `draft-receipt`;
  the receipt becomes an internal record, not a user-facing noun. Git
  parity: add stages, commit installs.
- `napl commit` — install what add staged, same decision table as today.
- `napl status` — the narrator: pending modules, attribution freshness,
  fix directives, and now the PLAN (`napl status --module <m>`): the
  INVARIANT requirements only — owned globs, placement root, projection
  ownership, receipt requirements, wave position — a pure function of the
  working tree's prompts, identical for every conforming implementation.
  Candidate-dependent validation is add's job, never the plan's.

`napl compile` and `napl draft-receipt` DIE AS PUBLIC SPELLINGS ONLY. The
compile derivation remains the internal engine of status, add, commit,
watch, and the lsp; the receipt remains the internal staged record add
produces and commit consumes. Nothing internal is deleted; the CLI
surface shrinks. The write path reads: status (what needs doing) ->
q | prompt (what the spec says) -> author -> add -> commit.

Deleted public spellings in this slice: `compile`, `draft-receipt`, and
the five `q <operation>` forms. Agent definitions and the
generation-workflow spec update in the same change.

## 6. Migration of existing frontmatter tests

After the toolchain slice lands, per prompt (napl-store.napl first — 526
vectors — then napl.napl, commands.napl):

- Verbatim moves: case data (`name`, `given`, `expect`) is byte-preserved
  into `::: test` blocks. Rewording is out of scope.
- PLACEMENT IS THE CONTRACT (maintainer): each block lands inside the
  section whose prose it sharpens, next to the relevant sentences —
  attribution-guided (the case's subject maps to a section), judgment
  applied per case by the migrating agent. A clump of directives at the
  head of the body, or blocks parked in unrelated sections, fails review
  regardless of the equality check passing.
- Machine check per migration commit: case-set equality on canonical
  (name, given, expect) VALUES — semantic equality under the value
  grammar, which byte-identical case data trivially satisfies — computed
  by the same extractor over both revisions' prompt bytes (the extractor
  is a pure function of prompt bytes + directiveVersion, so it applies to
  any revision; no legacy-parser dependence). Inequality blocks the
  commit.
- Each migration is a NORMAL validated commit, nothing special: the
  prompt edit shifts body-normalized lines, so the commit carries a fresh
  attribution map validated like any other (attribution rides commit; no
  automatic line-shifting side channel — that idea lives in the deferred
  toolchain-proposed-attribution spec). Code tree byte-frozen (napl_store)
  or behavior-frozen with tests green. P2 footprint: the module's prompt,
  its attribution record, nothing else.
- Legacy vectors missing `expect` (the current parser never validated
  bodies) surface during the module's first parse under the new grammar
  and are fixed in the prompt before or within the migration commit,
  loudly, case by case.

The strict flip (frontmatter `tests:` becomes a parse error) is a separate
later decision, taken when every workspace prompt has migrated.

## 7. Blast radius and verification

- Parser: directive recognition, the exact value grammar, diagnostics.
  Existing frontmatter vector parsing gains full case parsing for the
  document and the duplicate-name check. Directive recognition changes
  how the same source bytes are interpreted (text that was inert prose
  can now be a compile error), so the slice rides a CONTRACT_VERSION
  bump — the sanctioned identity transition; every module goes pending
  once under the new contract and re-commits. Two binaries claiming the
  same contract version can never disagree on a prompt's meaning.
- Query layer: document builder, embedded jq engine with `[input]`
  selection, `napl prompt`, usage extraction from receipts.
- Command surface: `add` replaces `draft-receipt`; `compile` deleted as a
  command (derivation internalized); `status --module` gains the plan;
  five `q` spellings deleted. Agent definitions and the
  generation-workflow spec updated in the same change.
- Manifest law fix (maintainer, 2026-07-28, riding this slice): the
  owned-shared byte-identity manifest design deadlocked dependency
  additions and is a design bug. `Cargo.toml` everywhere becomes a
  user-owned glue seam: never in candidates (invalid-candidate), never
  installed or recorded, workspace-members projection deleted; status
  diagnoses manifest/placement mismatches as observations. Module
  re-commits under contract 2 drop manifest paths from their outputs.
- Prompt fix riding along: napl.napl's lsp section says stale answers
  empty while its attribution section says stale serves marked stale; the
  lsp sentence is corrected (missing or unparseable answers empty; stale
  serves marked stale).
- New frontmatter vectors in napl.napl pinning: directive extraction
  determinism, duplicate-name error, unclosed-block error, document
  byte-stability across identical state, prompt-builder law inclusion,
  prompt-builder stale refusal, ref resolution in both directions.
- Battery: full cargo tests, lsp smoke, and a real pipeline smoke
  (`napl q ... | napl prompt` over a generated file, output inspected).

## Deferred, explicitly

Parent-plan phases (derivation, sanctioning, rendered tests, strict flip);
toolchain-proposed attribution (own spec:
2026-07-28-toolchain-proposed-attribution.md); `cost`/`blame`/`log`/`show`
deletion after expression parity is proven in practice; directive names
beyond `test`.
