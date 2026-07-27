# The attribution schema: prompt-line to file-line mappings

This module defines the serde types and validators for a NAPL **attribution
document**, the record mapping ranges of a prompt's body lines to the ranges of
generated file lines they produced. It is pure: no I/O. Bring in `serde`,
`serde_json`.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and
owned by the toolchain, leave it alone. Create this module as its own member
crate in a subdirectory named `schemas_attribution/`:
`schemas_attribution/Cargo.toml` (package name `schemas_attribution`) and
`schemas_attribution/src/lib.rs`. Touch nothing outside `schemas_attribution/`.
Ensure `cargo test` passes from the workspace root before finishing.

## Builds on the `schemas_line_range` module of this workspace

Every line range in this schema is an inclusive 1-based line range that accepts
several JSON spellings (a bare number `n` meaning `n..=n`, a one-element array
`[n]` meaning `n..=n`, or a two-element array `[a, b]`), with each endpoint
required to be an integer at least 1. That value type, and its lenient
deserializer, is the **`schemas_line_range`** module of this same workspace,
generated as a sibling member crate in the `schemas_line_range/` directory (so
`../schemas_line_range` relative to this crate). It exposes a public type
`LineRange` with public `start` and `end` fields (`u32`), a
`new(start, end)` constructor, equality, copy, and a serde `Deserialize` that
performs exactly the normalization above.

Use that generated sibling crate's `LineRange` for every line range below, do not reimplement line-range parsing here, and do not depend on any hand-written crate.

## The types

Expose these public types:

- `AttributionEntry`: one mapping entry, deserializable, comparable, cloneable,
  with public fields:
  - `prompt_lines: LineRange` whose JSON key is **`promptLines`** (camelCase).
  - `file: String`.
  - `lines: LineRange`.
  - `note: String` defaulting to the empty string when the key is absent.
- `Attribution`: a whole document, deserializable, comparable, cloneable, with
  public fields:
  - `module: String`.
  - `target: String`.
  - `entries: Vec<AttributionEntry>` defaulting to empty when absent.
  - `generated_by: Option<GeneratedBy>` whose JSON key is **`generatedBy`**
    (camelCase), defaulting to `None` when absent. It is the provenance of the
    **current** artifact only: the last successful gen that produced this
    attribution, a single fixed-size block overwritten on each gen. It carries no
    array and no history; the store event graph, not this document, holds the
    per-gen history. A reader tolerates its absence (an attribution written before
    this feature, or one whose gen captured no usage) and never fabricates it.
- `GeneratedBy`: the current artifact's model provenance, deserializable,
  comparable, cloneable, with public fields (every one a plain scalar, no nested
  arrays, so the block stays fixed-size):
  - `requested_model: String`, JSON key **`requestedModel`**. The model string the
    gen asked for after precedence resolution (the alias or id passed to the
    engine), for example `sonnet`.
  - `resolved_model: String`, JSON key **`resolvedModel`**. The exact model id the
    engine reported running, for example `claude-sonnet-4-5`; the empty string
    when the engine reported none.
  - `source: String`, JSON key **`source`**. Which layer supplied the requested
    model: one of `cli-flag`, `frontmatter`, or `lock`.
  - `engine: String`, JSON key **`engine`**. The coarse engine identifier, for
    example `claude`.
  - `attempts: u32`, JSON key **`attempts`**. The number of coding-agent attempts
    this gen ran, burned attempts included.
  - `input_tokens: u64`, JSON key **`inputTokens`**; `output_tokens: u64`, JSON
    key **`outputTokens`**; `cache_read_tokens: u64`, JSON key
    **`cacheReadTokens`**; `cache_write_tokens: u64`, JSON key
    **`cacheWriteTokens`**. The four token totals summed across every attempt of
    this gen.
  - `cost_usd: String`, JSON key **`costUsd`**. The total cost across every attempt
    as a decimal string in US dollars, exactly as the engine reported it (never a
    float, so the document bytes stay stable); the string `0` when no cost was
    reported.
  - `duration_ms: u64`, JSON key **`durationMs`**. The total wall-clock
    milliseconds summed across every attempt.
  - `num_turns: u32`, JSON key **`numTurns`**. The total model turns summed across
    every attempt.
  - `timestamp: String`, JSON key **`timestamp`**. When this gen was recorded.

This block holds ONLY the fields that answer "what generated this, what did it
cost, how hard was it". It deliberately carries no session id, no service tier,
and no raw engine-envelope passthrough.

## Validation

- `validate_attribution(value: serde_json::Value) -> Result<Attribution, _>`:
  deserialize the JSON value into an `Attribution`, then validate it. `module`
  must not be empty, `target` must not be empty, and every entry's `file` must
  not be empty. A structurally malformed value (for example a line range that is
  not an integer, such as `1.5`) is a deserialization error. A present
  `generatedBy` block deserializes into the `GeneratedBy` type and round-trips
  unchanged; it adds no new semantic check of its own and its absence is never an
  error. An entry missing
  its `file`, or with an empty `file`, is rejected. Rejection is an error, not a
  panic.
- `parse_attribution_entries(value: serde_json::Value) -> Result<Vec<AttributionEntry>, _>`:
  if the value is **not** a JSON array, return an empty list (no error).
  Otherwise deserialize it as a list of entries and validate each entry's
  non-empty `file`. A malformed list (an entry whose `promptLines` is a string,
  say) is an error.

Because line ranges deserialize leniently, a single-line spelling normalizes:
an entry with `"promptLines": [8]` and `"lines": 3` yields `prompt_lines`
`8..=8` and `lines` `3..=3`. A missing `note` yields the empty string.

## Lookup

- `entries_at_body_line(attribution: &Attribution, body_line: u32) -> Vec<&AttributionEntry>`:
  return references to every entry whose `promptLines` range contains
  `body_line` (inclusive on both ends), in document order.

For example, given a document whose entries are
`{promptLines:[2,2], note:"builds the greeting"}`,
`{promptLines:[3,4], note:"trims whitespace"}`, and
`{promptLines:[3,3], note:"covers trimming"}`, the entries at body line 3 are the
two whose ranges contain 3 ("trims whitespace" and "covers trimming"), body line
2 yields only "builds the greeting", and body line 9 yields none.
