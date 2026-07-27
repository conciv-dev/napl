# A focused YAML emitter matching `eemeli/yaml` block style

This module renders NAPL's on-disk documents (attribution, IR, machine-layer) as
YAML **byte-for-byte identical** to what the JavaScript `yaml` package
(`eemeli/yaml`) `stringify` produces for these document shapes. The exact bytes
are load-bearing, the corpus pins them, so reproduce the block style and scalar
heuristics precisely. It is pure: no I/O. Bring in `serde_json`.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and
owned by the toolchain, leave it alone. Create this module as its own member
crate in a subdirectory named `yaml/`: `yaml/Cargo.toml` (package name `yaml`)
and `yaml/src/lib.rs`. Touch nothing outside `yaml/`. Ensure `cargo test` passes
from the workspace root before finishing.

## Builds on four modules of this workspace

Read each generated sibling crate's public types and fields to drive serialization, do not reimplement any of them here, and do not depend on any hand-written crate.

- **`schemas_line_range`** (`../schemas_line_range`): `LineRange`, an inclusive
  1-based range with public `start`/`end` fields (`u32`).
- **`schemas_attribution`** (`../schemas_attribution`): `Attribution` with public
  fields `module: String`, `target: String`, `entries: Vec<AttributionEntry>`;
  and `AttributionEntry` with public `prompt_lines: LineRange`, `file: String`,
  `lines: LineRange`, `note: String`.
- **`schemas_ir`** (`../schemas_ir`): `Ir` with public `module: String`,
  `deps: Vec<String>`, `types: Vec<IrType>`, `functions: Vec<IrFunction>`,
  `tests: Vec<IrTest>`; `IrType` with public `name`/`description`; `IrFunction`
  with public `name`/`signature`/`behavior`; `IrTest` with public `name` and
  `given`/`expect` (each a `serde_json::Value`).
- **`schemas_ml`** (`../schemas_ml`): `Ml` with public `module: String`,
  `target: String`, `entries: Vec<MlEntry>`; `MlEntry` with public
  `prompt_lines: LineRange`, `kind: MlKind`, `message: String`,
  `reasoning: String`, `suggestion: Option<String>`; and `MlKind` with variants
  `Ambiguity`, `Assumption`, `Note`, `NoOp`.

## The value model

Expose a public enum `Yaml` (`Debug`, `Clone`, `PartialEq`) with variants:
`Null`, `Bool(bool)`, `Int(i64)`, `Float(f64)`, `Str(String)`, `Seq(Vec<Yaml>)`,
and `Map(Vec<(String, Yaml)>)` (a mapping whose key insertion order is preserved).

## Scalar rendering

A **string scalar** renders as follows:

- The empty string renders as `""` (two double quotes).
- If the string is *plain-representable* (rules below), it renders verbatim, with
  no quoting.
- Otherwise, if it contains a double-quote character, no apostrophe, no newline, and
  no control character, it renders single-quoted: wrap in `'…'`, doubling any
  apostrophe (there are none in this branch). So `"loudly" is vague` →
  `'"loudly" is vague'`. A string carrying a newline or a control character never
  takes this branch, because a single-quoted scalar cannot carry those safely; it
  falls through to the double-quoted branch below.
- Otherwise it renders double-quoted: wrap in `"…"` and escape its characters in a
  single left-to-right pass so that no escape is ever re-escaped: `"`→`\"`,
  `\`→`\\`, newline→`\n`, tab→`\t`, carriage-return→`\r`, and every remaining
  control character (any codepoint below `0x20`, and `0x7f`) as `\x` followed by its
  two lowercase hexadecimal digits; every other character passes through. This
  branch is total and lossless for arbitrary content: embedded double quotes,
  backticks, backslashes, literal `\n` two-character sequences, real newlines, and
  control characters all survive it, so the emitted scalar always parses back to the
  exact input string.

A non-empty string is **plain-representable** only when ALL of these hold:

- Its first and last characters are not whitespace.
- It contains no newline and no control character (a control character is any
  codepoint below `0x20` other than newline, or the codepoint `0x7f`).
- Its first character is none of these indicators:
  `,` `[` `]` `{` `}` `#` `&` `*` `!` `|` `>` `'` `"` `%` `@` `` ` ``.
- If its first character is `-`, `?`, or `:`, it has a second character and that
  second character is not a space. (So `-`, `- x`, `: `, etc. are not plain, but
  `colon:nospace` is, the leading char is a letter.)
- It does not contain `": "` (colon followed by space), does not end with `:`, and
  does not contain `" #"` (space followed by hash).
- It does not resolve as a non-string core-schema value (rule below).

A string **resolves as a non-string** when it is exactly one of the null/boolean
literals `null`, `Null`, `NULL`, `~`, `true`, `True`, `TRUE`, `false`, `False`,
`FALSE`; OR it parses as a **core integer**; OR it parses as a **core float**:

- **Core integer**: after stripping a single leading `+` or `-`: a `0x` prefix
  followed by one or more ASCII hex digits; or a `0o` prefix followed by one or
  more octal digits (`0`–`7`); or one or more ASCII decimal digits.
- **Core float**: after stripping a single leading `+` or `-`, the body is
  `.inf`/`.Inf`/`.INF`, or the whole string is `.nan`/`.NaN`/`.NAN`; otherwise
  split the body on `e`/`E` into a mantissa and optional exponent, the mantissa
  must contain a `.` with all-digit (possibly empty) integer and fraction parts
  and at least one digit overall (a body with no `.` is an integer, not a float),
  and if an exponent is present it must be one or more digits after an optional
  sign.

So `yes`, `on`, `Off`, `no`, `it's fine`, `colon:nospace`, and
`Returns the string Hello, name!` stay plain; while `true`, `123`, `null`, `~`,
`1.5`, `0x10`, `.inf`, `greet(name: string): string`, `a: b`, `has # hash`,
`- dashlead`, `end colon:`, `#leadinghash`, `" leadingspace"`,
`"trailingspace "`, and `only ' apostrophe: with colon` are double-quoted.

A **non-string** scalar renders as: `Null` → `null`; `Bool` → `true`/`false`;
`Int` → its decimal form; `Float` → its Rust `f64` `to_string` form.

## Round-trip safety for cited fixture content

Machine-layer and IR derivation text (`message`, `reasoning`, `suggestion`,
`description`) routinely cites fixture literals that carry double quotes, backticks,
backslashes, literal `\n` two-character sequences, and real newline bytes. Every
such scalar must serialize so that a YAML parser reads it back as the exact input,
with no truncation, no folding of a newline into a space, and no scan failure. The
frontmatter pins three of these content classes as dedicated cases, each carrying
its exact input `scalar`, the exact `emitted` scalar bytes, and a `parses_back_to`
input the emitted scalar must round-trip to: the case embeds the emitted scalar as a
mapping value, parses that one-key document with a YAML parser, and asserts the
recovered string equals the input verbatim. For those parse-back assertions bring in
`serde_yaml` (version `0.9`) as a dev-dependency; add no other external dependency.
Each of the three frontmatter round-trip cases is realized by exactly one dedicated
verbatim test, bound to that case by name, and no representative, paraphrased,
shortened, seeded-then-completed, or otherwise stand-in scalar discharges any of them.
Inside its test each case hands `render_string_scalar` that case's exact input
`scalar`, reproduced byte for byte as the frontmatter case writes it, asserts with
`assert_eq` that the emitted result equals that case's exact `emitted` value,
reproduced byte for byte as the frontmatter case writes it, and then parses the emitted
scalar as the value of a one-key mapping document and asserts the recovered string
equals that case's `parses_back_to` input verbatim. The frontmatter case's `scalar` and
`emitted` are the sole source of both literals: copy every character of each, never
just a leading fragment, and never invent, shorten, or paraphrase the remainder of the
scalar. The exact input scalar each test must feed, character for character, is:

- The `embedded-double-quote` case: the text `the mapl cites "error":"" here`, then a
  real newline byte, then the text `and drops nothing`, and nothing else.
- The `backtick-and-backslash-n` case: the text ``SEG_PROTECTED is "Keep `a.b` literal.
  Fin.\n"`` where that `\n` is a literal two-character backslash-then-n sequence inside
  the quoted citation, then a real newline byte, then the text `per its bytes`, and
  nothing else.
- The `quotes-plus-backslashes` case: the text `BD_RICH path is "a\b" and hash "xyz"`
  where that `\b` is a literal two-character backslash-then-b sequence, then a real
  newline byte, then the text `stays escaped`, and nothing else.

The asserted `emitted` value in each test is exactly that case's frontmatter `emitted`
field, not a re-derivation. Because every one of these three input scalars carries a
real newline byte, each renders through the double-quoted branch: its `emitted` value
begins and ends with a double-quote character, escapes each interior double quote as
backslash-quote, each interior backslash as a doubled backslash, and the real newline
as backslash-n. A test whose scalar omits that real newline, that stops at the leading
words and continues with invented text, or that routes the case through the
single-quoted branch and asserts a `'…'` emission, does not exercise the pinned case and
does not discharge it. None of the three checks is ever weakened to a mere is_ok, an
inequality, or a length-only assertion, and a neighboring or narrower test never counts
as any of these three dedicated verbatim tests.

## Document rendering

`to_yaml_document(node: &Yaml) -> String` renders a whole document in block style
with a trailing newline (`\n`). Build the body as a list of lines joined by `\n`,
then append one `\n`.

- A **non-empty map** renders as block entries at indent 0. An **empty map**
  renders inline as `{}`. A **non-empty sequence** renders as block items at
  indent 0. An **empty sequence** renders inline as `[]`. Any other node (a
  scalar) renders as its single scalar line.

Block **map** emission at a given indent, for each `(key, value)` in order (the
key rendered as a string scalar by the rules above):

- If the value is a non-empty sequence: emit `{indent}{key}:` then the sequence as
  a block indented by `indent + 2`.
- If the value is a non-empty map: emit `{indent}{key}:` then the map as a block
  indented by `indent + 2`.
- Otherwise emit `{indent}{key}: {scalar}` on one line, where an empty sequence
  value is `[]`, an empty map value is `{}`, and any other value is its scalar
  rendering.

Block **sequence** emission at a given indent, for each item in order:

- If the item is a non-empty map: emit the map as a block at `indent + 2`, then
  turn its first line into a `- ` item, the first emitted line is
  `{indent}- {firstLineWithoutItsLeadingIndentOfIndent+2}` and the remaining
  lines follow unchanged.
- If the item is a non-empty sequence: emit `{indent}-` then the inner sequence as
  a block at `indent + 2`.
- Otherwise emit `{indent}- {scalar}` (empty sequence → `[]`, empty map → `{}`,
  else the scalar rendering).

Indentation is spaces; each nesting level adds 2.

## Document serializers

`line_range(range: LineRange) -> Yaml` builds `Seq[Int(start), Int(end)]` (each
endpoint as an `Int`).

`attribution_to_yaml(attribution: &Attribution) -> String` renders the document
`Map` with keys in this order: `module` (string), `target` (string), `entries`
(a sequence; each entry is a `Map` with keys `promptLines` = `line_range(prompt_lines)`,
`file` = string, `lines` = `line_range(lines)`, `note` = string), and, **only when
the attribution's `generated_by` is `Some`**, a final `generatedBy` key (the block
is omitted entirely when `generated_by` is `None`, so an attribution without
provenance renders byte-identically to before this amendment). The `generatedBy`
value is a `Map` with keys in exactly this order, each a scalar: `requestedModel`
(string), `resolvedModel` (string), `source` (string), `engine` (string),
`attempts` (`Int`), `inputTokens` (`Int`), `outputTokens` (`Int`),
`cacheReadTokens` (`Int`), `cacheWriteTokens` (`Int`), `costUsd` (a **string**
`Str` node, so it renders through the string-scalar path and, being numeric-looking,
emits double-quoted and reads back as a string, never as a float), `durationMs`
(`Int`), `numTurns` (`Int`), `timestamp` (string). For module
`greeting`, target `typescript`, and one entry (promptLines `[1,1]`, file
`greet.ts`, lines `[1,1]`, note `builds the greeting string`), with no
`generated_by`, it produces exactly:

```
module: greeting
target: typescript
entries:
  - promptLines:
      - 1
      - 1
    file: greet.ts
    lines:
      - 1
      - 1
    note: builds the greeting string
```

When `generated_by` is `Some` (requestedModel `sonnet`, resolvedModel
`claude-sonnet-4-5`, source `frontmatter`, engine `claude`, attempts `2`,
inputTokens `1000`, outputTokens `500`, cacheReadTokens `0`, cacheWriteTokens `0`,
costUsd `0.0525`, durationMs `12345`, numTurns `2`, timestamp
`2026-07-27T00:00:00Z`), the same document additionally ends with:

```
generatedBy:
  requestedModel: sonnet
  resolvedModel: claude-sonnet-4-5
  source: frontmatter
  engine: claude
  attempts: 2
  inputTokens: 1000
  outputTokens: 500
  cacheReadTokens: 0
  cacheWriteTokens: 0
  costUsd: "0.0525"
  durationMs: 12345
  numTurns: 2
  timestamp: 2026-07-27T00:00:00Z
```

The `costUsd` value emits double-quoted because the string `0.0525` resolves as a
core float and so routes through the double-quoted string branch; the `timestamp`
value emits plain because `2026-07-27T00:00:00Z` is neither a core integer nor a
core float nor a null/boolean literal and carries no plain-blocking indicator.

`ml_to_yaml(ml: &Ml) -> String` renders a `Map` with keys `module`, `target`,
`entries`. Each entry is a `Map` with keys, in order: `promptLines` =
`line_range(prompt_lines)`, `kind` = the kind string (`Ambiguity`→`ambiguity`,
`Assumption`→`assumption`, `Note`→`note`, `NoOp`→`no-op`), `message`,
`reasoning`, and, only when `suggestion` is `Some`, `suggestion`. An empty
entries list renders as `entries: []`.

`ir_to_yaml(ir: &Ir) -> String` renders a `Map` with keys, in order: `module`
(string), `deps` (a sequence of strings), `types` (a sequence of `Map`s with
`name`, `description`), `functions` (a sequence of `Map`s with `name`,
`signature`, `behavior`), and `tests` (a sequence of `Map`s with `name`, `given`,
`expect`, where `given`/`expect` are each a `serde_json::Value` converted to
`Yaml` by the rule below). Empty sequences render inline as `[]`.

`json_to_yaml(value: &serde_json::Value) -> Yaml` converts a JSON value: JSON
null → `Null`; bool → `Bool`; a number that is an exact `i64` → `Int`, else
`Float` (of its `f64`); string → `Str`; array → `Seq` of converted items; object
→ `Map` of converted entries preserving key order.
