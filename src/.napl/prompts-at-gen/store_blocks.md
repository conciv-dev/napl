# Store block index: two-level prompt segmentation over the content-addressed store

This module defines the `block-index` object kind of the NAPL content-addressed
store, and the pure segmentation that produces it. A block index is a two-level
occurrence index over a prompt blob's bytes: a first structural level of **atom**
records (frontmatter fields and markdown body blocks) that tile the whole
document, and a second level of **sub-span** records giving sentence precision
inside prose atoms. The index carries byte and line spans against the stored
prompt bytes, so those bytes reconstruct exactly and line-based coordinates map
onto occurrences by span intersection. It is pure: no filesystem, no I/O, no
clocks, no randomness. Bring in `serde` and `serde_json`.

## Scope boundary: which object kind lives here

The store has six object kinds. This module owns exactly one of them, the
`block-index` kind, whose serde types the neighboring `store_objects` module
deliberately deferred to this module. The other five kinds are out of scope here
and are never redefined in this crate: `blob`, `tree`, `module-state`, `event`,
and `snapshot`. This module never references another object by structure; where
it names another object it uses that object's content-addressed name, the
sixty-four-character lowercase hexadecimal SHA-256 string. The block index does
not embed the prompt blob; it indexes bytes the caller supplies.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and
owned by the toolchain, leave it alone. Create this module as its own member
crate in a subdirectory named `store_blocks/`: `store_blocks/Cargo.toml` (package
name `store_blocks`) and `store_blocks/src/lib.rs`. Touch nothing outside
`store_blocks/`. Ensure `cargo test` passes from the workspace root before
finishing.

## Builds on two modules of this workspace

This crate composes on two generated sibling crates. Use each one's public API,
do not reimplement its types or logic, and do not depend on any hand-written
crate. Depend on exactly these two, and do not bring in the `sha2` crate directly:
the content digests below come from `hash`, and the object framing comes from
`store_hash`.

- **`hash`** (`../hash`) exposes `hash::content_hash(content: &str) -> String`,
  the bare SHA-256 content digest: the lowercase-hexadecimal SHA-256 of the
  UTF-8 bytes of `content`, sixty-four characters. This is what a block index
  stores in every `contentHash` field, an identification digest over an atom's or
  a sub-span's exact bytes. It is not an object name (it carries no envelope); use
  it for every `contentHash` this module computes, and never reimplement SHA-256.
- **`store_hash`** (`../store_hash`) supplies the object framing for the whole
  block-index object:
  - `store_hash::ObjectKind`, whose variant `store_hash::ObjectKind::BlockIndex`
    names this kind; its wire token `block-index` comes from `store_hash`, never
    re-spelled here.
  - `store_hash::canonical_json(value: &serde_json::Value) -> Vec<u8>`, the
    canonical JSON encoder (keys sorted recursively, compact, one trailing
    newline) that turns a serialized value into its canonical bytes.
  - `store_hash::envelope_bytes(kind: store_hash::ObjectKind, payload: &[u8]) ->
    Vec<u8>` and `store_hash::object_name(kind: store_hash::ObjectKind, payload:
    &[u8]) -> String`, the typed envelope framing and the SHA-256 object name over
    those envelope bytes.
  - `store_hash::verify_object(name: &str, bytes: &[u8]) ->
    Result<store_hash::VerifiedObject, store_hash::VerifyError>`, the read
    verifier the round-trip test passes a freshly built object through;
    `store_hash::VerifiedObject` has public fields `kind: store_hash::ObjectKind`
    and `payload: Vec<u8>`.

The distinction is load-bearing: a `contentHash` is a bare `hash::content_hash`
digest of raw bytes, while the block-index object's own name is a
`store_hash::object_name` over its canonical-JSON envelope. The two never
substitute for each other.

## Content hashes are plain strings

Every `contentHash` and every content-addressed name is carried as a `String`,
matching the rest of the workspace, never a newtype. A well-formed digest or name
is sixty-four lowercase hexadecimal characters (`0` through `9`, `a` through `f`).
The validator below rejects any hash-typed field whose string is not exactly that
shape. The lowercase rule is exact and intentional: an uppercase hexadecimal
digit makes a digest ill-formed and the validator rejects it as
`MalformedHash`, because `hash::content_hash` emits lowercase and this module
never re-cases a digest. This module never computes a digest except by delegating
to `hash::content_hash`.

## The block-index object

Expose a public struct `BlockIndex` (deriving `Debug`, `Clone`, `PartialEq`,
`Eq`, `serde::Serialize`, and `serde::Deserialize`, with
`#[serde(deny_unknown_fields)]`), one prompt blob's segmentation index. Public
fields:

- `seg_version: u32`, serde field name `segVersion`. The segmentation format
  version, versioned independently of the store-wide hash format version. It is a
  `u32`, always serialized. A `segVersion` bump regenerates indexes from stored
  prompt blobs without changing prompt identity.
- `atoms: Vec<AtomRecord>`, serde field name `atoms`. The first-level structural
  records in document order, always present, an empty document serializing as
  `[]`.
- `sub_spans: Vec<SubSpanRecord>`, serde field name `subSpans`. The second-level
  sentence records, ordered by parent atom then sub-index, always present, an
  empty set serializing as `[]`.

Expose a public struct `AtomRecord` (same derives, same
`#[serde(deny_unknown_fields)]`), one first-level block. Public fields, each a
`u32` except the hash:

- `atom_index: u32`, serde field name `atomIndex`. The atom's zero-based position
  in document order. Atom occurrence identity is the pair `(contentHash,
  atomIndex)`.
- `content_hash: String`, serde field name `contentHash`. The `hash::content_hash`
  of the atom's exact bytes.
- `byte_start: u32`, serde field name `byteStart`, and `byte_end: u32`, serde
  field name `byteEnd`. The atom's half-open byte range `[byteStart, byteEnd)`
  against the prompt bytes.
- `line_start: u32`, serde field name `lineStart`, and `line_end: u32`, serde
  field name `lineEnd`. The atom's inclusive one-based line range.

Expose a public struct `SubSpanRecord` (same derives, same
`#[serde(deny_unknown_fields)]`), one second-level sentence span anchored to its
enclosing atom. Public fields, each a `u32` except the hash:

- `parent_atom_index: u32`, serde field name `parentAtomIndex`. The `atomIndex` of
  the enclosing atom.
- `sub_index: u32`, serde field name `subIndex`. The sub-span's zero-based
  position within its parent atom. Sub-span occurrence identity is the triple
  `(parentAtomIndex, subIndex, contentHash)`.
- `content_hash: String`, serde field name `contentHash`. The `hash::content_hash`
  of the sub-span's exact bytes.
- `byte_start: u32`, serde field name `byteStart`, and `byte_end: u32`, serde
  field name `byteEnd`. The sub-span's half-open byte range against the prompt
  bytes.
- `line_start: u32`, serde field name `lineStart`, and `line_end: u32`, serde
  field name `lineEnd`. The sub-span's inclusive one-based line range.

## The error type

Expose a public enum `StoreBlockError` (deriving `Debug`, `Clone`, `PartialEq`,
and `Eq`) with exactly these variants, one per failure mode of the validator
below:

- `Malformed(String)`, carrying the underlying deserialization message, for any
  structural or type failure surfaced by serde (an unknown field, a missing
  required field, a value of the wrong JSON type, an integer outside `u32`).
- `MalformedHash`, a `contentHash` that is not sixty-four lowercase hex.
- `InvalidSegVersion`, a `segVersion` below 1.
- `InvalidSpan`, an atom or sub-span whose `byteStart` exceeds its `byteEnd`, or
  whose `lineStart` exceeds its `lineEnd`.
- `UnknownParentAtom`, a sub-span whose `parentAtomIndex` names no atom.
- `NonSequentialAtomIndex`, an atom whose `atomIndex` does not equal its
  zero-based position in the `atoms` array, so duplicated, skipped, or
  out-of-order atom records are all rejected.
- `AtomsNotTiled`, atoms that do not tile the document contiguously: a first atom
  whose `byteStart` is not 0, or an atom whose `byteStart` does not equal the
  previous atom's `byteEnd` (an overlap or a gap).
- `NonSequentialSubIndex`, a sub-span whose `subIndex` does not equal its
  zero-based position within its parent atom's run of sub-spans, so duplicated,
  skipped, or out-of-order sibling records are all rejected.
- `SubSpanOutsideParent`, a sub-span whose byte range is not wholly within its
  parent atom's byte range.
- `SubSpansNotTiled`, sibling sub-spans of one atom that do not tile that atom's
  byte range exactly: a first sibling whose `byteStart` is not the parent atom's
  `byteStart`, a sibling whose `byteStart` does not equal the previous sibling's
  `byteEnd`, or a last sibling whose `byteEnd` is not the parent atom's `byteEnd`.

## Validating a block-index

Expose `validate_block_index(value: serde_json::Value) -> Result<BlockIndex,
StoreBlockError>`: deserialize the JSON value into a `BlockIndex`, returning
`StoreBlockError::Malformed` (carrying serde's message) on any deserialization
failure, then apply these semantic checks, returning the first failure in this
order:

- `segVersion` must be at least 1; since it is a `u32` this fails exactly when it
  is 0, as `StoreBlockError::InvalidSegVersion`.
- Every `contentHash`, on every atom and every sub-span, must be a well-formed
  digest (sixty-four lowercase hex), else `StoreBlockError::MalformedHash`.
- For every atom and every sub-span, `byteStart` must be less than or equal to
  `byteEnd`, and `lineStart` less than or equal to `lineEnd`, else
  `StoreBlockError::InvalidSpan`.
- Every sub-span's `parentAtomIndex` must be strictly less than the number of
  atoms, else `StoreBlockError::UnknownParentAtom`.
- Every atom's `atomIndex` must equal its zero-based position in the `atoms`
  array, else `StoreBlockError::NonSequentialAtomIndex`. This one check rejects a
  duplicated `atomIndex`, an `atomIndex` that skips a value, and atom records
  serialized out of document order.
- The atoms must tile the document with no gaps and no overlaps: when there is at
  least one atom the first atom's `byteStart` is 0, and every later atom's
  `byteStart` equals the previous atom's `byteEnd`, else
  `StoreBlockError::AtomsNotTiled`.
- Within each parent atom's run of sub-spans (sub-spans sharing a
  `parentAtomIndex`, which appear consecutively because sub-spans are ordered by
  parent atom then sub-index), each sub-span's `subIndex` must equal its
  zero-based position in that run, else `StoreBlockError::NonSequentialSubIndex`.
  This one check rejects a duplicated `subIndex`, a `subIndex` that skips a value,
  and sibling records serialized out of order.
- Every sub-span's byte range must be wholly within its parent atom's byte range,
  that is `byteStart` at least the parent atom's `byteStart` and `byteEnd` at most
  the parent atom's `byteEnd`, else `StoreBlockError::SubSpanOutsideParent`.
- The sub-spans of one atom must tile that atom's byte range exactly: the first
  sibling's `byteStart` equals the parent atom's `byteStart`, every later
  sibling's `byteStart` equals the previous sibling's `byteEnd`, and the last
  sibling's `byteEnd` equals the parent atom's `byteEnd`, else
  `StoreBlockError::SubSpansNotTiled`. An atom with no sub-spans (a frontmatter,
  heading, fenced-block, or whitespace atom) imposes no tiling requirement of its
  own; the tiling requirement binds only atoms that carry at least one sub-span.

These occurrence-index invariants make an accepted `BlockIndex` a genuine ordered
two-level tiling, not merely a serde-shaped value: a downstream reader may treat a
validated index as an ordered, tiled occurrence index. The check order is exactly
the order listed above, so `UnknownParentAtom` is decided before any sub-span is
resolved against its parent, and the returned error is the first failure in that
order.

The struct deserialization is plain serde with `#[serde(deny_unknown_fields)]` on
all three structs; no hand-written deserializer is needed, and there is no
adjacently tagged enum anywhere in this module.

## Naming a block-index object through `store_hash`

Expose `block_index_object_name(index: &BlockIndex) -> String`, the object's name:
serialize the value to a `serde_json::Value`, and return
`store_hash::object_name(store_hash::ObjectKind::BlockIndex,
&store_hash::canonical_json(&value))`. This does not reimplement canonical JSON,
envelope framing, or hashing; it calls `store_hash`. The canonical bytes fed to
the envelope are exactly `store_hash::canonical_json` applied to the serialized
value, so a round-trip through `store_hash::verify_object` over the framed
envelope succeeds and reports `store_hash::ObjectKind::BlockIndex`.

## The segmentation version constant

Expose the public constant `pub const SEG_VERSION: u32 = 1`, the current
segmentation format version this module emits by default.

## Segmenting a prompt

Expose `segment(prompt: &str, seg_version: u32) -> BlockIndex`, the pure
segmentation. It reads the prompt text, partitions it into atoms that tile the
whole document, computes sentence sub-spans inside prose atoms, and returns a
`BlockIndex` whose `segVersion` is the given `seg_version`. Every `contentHash` is
`hash::content_hash` of the exact bytes the record spans. It is deterministic: no
LLM, no I/O, no randomness. An empty prompt yields a `BlockIndex` with no atoms and
no sub-spans.

Input contract: `segment` has one precondition, that the prompt's byte length fit
in a `u32`, that is fewer than 4294967296 bytes. Byte offsets, line numbers, atom
indices, and sub-indices are all carried as `u32`, and NAPL prompt blobs are far
below this bound (kilobytes, not gigabytes), so the precondition holds for every
real prompt. Under this precondition `segment` is total: it returns a `BlockIndex`
for every input, with no panic and no error path, since the design gives `segment`
no fallible return. A prompt at or beyond the `u32` byte bound is outside the
contract and its offsets are not required to be meaningful; callers bound prompt
size before segmenting rather than passing gigabyte inputs.

Byte offsets throughout are UTF-8 byte offsets into `prompt`; line and atom and
sub-span boundaries always fall on character boundaries (they are placed only at
line starts or at ASCII boundary bytes), so every span slices `prompt` into valid
text and the pieces concatenate back to `prompt` exactly.

### Lines

Split `prompt` into lines on the newline byte `\n` (`0x0A`). Each line consists of
its content bytes plus its terminating `\n` if it has one; the final line has no
terminating `\n` when the document does not end in one. Every byte belongs to
exactly one line, so the lines concatenate back to `prompt`. Lines are numbered
from 1. A line's **content** is its bytes with a single trailing `\n` removed if
present. An empty prompt has zero lines; the prompt `\n` has exactly one line
whose content is empty.

Classify a line by its content (all byte tests are on ASCII bytes):

- **blank**: content is empty, or every byte of content is a space (`0x20`) or a
  tab (`0x09`).
- **fence**: content, after removing any leading spaces and tabs, begins with
  three consecutive backtick bytes (each `0x60`).
- **heading**: the first byte of content is `#` (`0x23`).
- **list-item**: content, after removing any leading spaces and tabs, either
  begins with one of `-` `*` `+` immediately followed by a space, or begins with a
  non-empty run of ASCII digits immediately followed by `.` or `)` and then a
  space.
- **frontmatter fence**: content is exactly the three bytes `---`.
- **top-field**: the content's first byte is an ASCII letter, digit, or underscore,
  and the maximal leading run of bytes drawn from ASCII letters, digits,
  underscore, and hyphen is immediately followed by a colon `:`. The asymmetry is
  intentional and exact: a hyphen may appear inside the run but never as the first
  byte, so `a-b:` is a top-field while `-b:` is not, which keeps a `- ` list-item
  marker from ever reading as a top-field key.

### Regions

If the document has at least one line and line 1's content is exactly `---`, look
for the next line (line 2 onward) whose content is exactly `---`; call it the
closing fence. If a closing fence exists at line `c`, the frontmatter region is
lines 1 through `c` inclusive and the body region is lines `c + 1` onward. If line
1 is `---` but no closing fence exists, or line 1 is not `---`, there is no
frontmatter and the entire document is body.

### Atoms

Atoms tile the whole document: every line belongs to exactly one atom, atoms are
contiguous and in document order, and `atomIndex` numbers them from 0. An atom's
`byteStart` is its first line's starting byte offset, its `byteEnd` is its last
line's ending byte offset, its `lineStart` and `lineEnd` are its first and last
line numbers, and its `contentHash` is `hash::content_hash` of the prompt slice
`[byteStart, byteEnd)`.

Determine atom boundaries by choosing which lines start a new atom.

In the frontmatter region (when present): the opening fence line (line 1) starts
an atom; every top-field line strictly between the two fences starts an atom; and
the closing fence line starts an atom. Lines that are neither the fences nor
top-field lines (indented values, list items, blank lines inside the
frontmatter) attach to the atom of the preceding boundary. Frontmatter atoms are
structural and never carry sub-spans.

In the body region, scan the body lines in order carrying a boolean
`inside a fenced block` (initially false) and the classification context of the
previous body line. The first body line always starts an atom. For each body line
after the first:

- If currently inside a fenced block: this line does not start an atom; if its
  content is a fence, the fenced block now closes (record that the previous line
  closed a fence and clear the inside-a-fenced-block flag), otherwise it is fenced
  content. Move on.
- Otherwise the line starts a new atom if and only if any of these hold: its
  content is a fence; or its content is a heading; or its content is a list-item;
  or its content is non-blank and the previous body line was blank, was a heading,
  or closed a fenced block.
- After deciding, update the context: a fence line opens a fenced block (set the
  flag); otherwise remember whether this line was blank, a heading, a list-item,
  or plain.

This makes each heading its own atom, each fenced block one atom from its opening
fence through its closing fence (an unterminated fence runs to the end of the
document), each list item its own atom, and each paragraph one atom; trailing
blank lines are absorbed into the atom they follow, and a blank line never starts
an atom.

### Sub-spans

Compute sub-spans only for a **prose atom**: a body atom whose first line is
neither a heading nor a fence, and whose byte slice contains at least one
non-whitespace byte. Frontmatter atoms, heading atoms, fenced-block atoms, and
atoms that are entirely whitespace produce no sub-spans. For a prose atom, run the
sentence splitter below over the atom's byte slice; it yields one or more spans
that tile the atom's bytes. Each becomes a `SubSpanRecord` whose `parentAtomIndex`
is the atom's `atomIndex`, whose `subIndex` numbers the spans from 0 within the
atom, whose `byteStart` and `byteEnd` are the sub-span's absolute byte offsets into
`prompt`, whose `lineStart` and `lineEnd` are the one-based line numbers of the
sub-span's first byte and of its last byte, and whose `contentHash` is
`hash::content_hash` of the sub-span's exact bytes.

A sub-span is never empty: `byteEnd` is strictly greater than `byteStart`, because
the splitter emits a boundary only where a following sentence opener exists and
the final span runs to the non-empty atom's end. Its last byte is therefore the
byte at `byteEnd - 1`, and `lineEnd` is the one-based number of the line
containing that byte. So a sub-span that ends in its own line's terminating
newline has that newline as its last byte and takes its `lineEnd` from that line,
not from the line after it.

The splitter is conservative: an atom it cannot split with certainty stays a
single sub-span equal to the whole atom, so ambiguity can only coarsen a bundle,
never corrupt one. The sub-spans of one atom always concatenate back to that
atom's bytes, tiling the atom with no gaps and no overlaps.

### The sentence splitter

Given the atom's bytes `t`, scan left to right carrying a boolean `inside
backticks` (initially false) and the current sub-span start offset (initially 0):

- If the current byte is a backtick `` ` `` (`0x60`), flip `inside backticks` and
  advance.
- Else if `inside backticks` is true, advance (a terminator inside backticks never
  ends a sentence).
- Else if the current byte is a **terminator** (`.` `0x2E`, `!` `0x21`, or `?`
  `0x3F`):
  - If it is a **protected dot** (rules below), advance.
  - Otherwise look ahead from just after the terminator: skip a run of whitespace
    bytes (space `0x20`, tab `0x09`, newline `0x0A`, carriage return `0x0D`); if at
    least one whitespace byte was skipped and the next byte exists and is an
    **opener** (an uppercase ASCII letter `A` through `Z`, or an ASCII digit `0`
    through `9`), a sentence boundary falls at that opener: emit the sub-span from
    the current start up to (not including) the opener's offset, set the current
    start to the opener's offset, and continue scanning from there.
  - If the look-ahead does not find whitespace-then-opener, advance.
- Else advance.

After the scan, emit the final sub-span from the current start to the end of `t`.
If the scan found no boundary at all, the whole atom is a single sub-span. The
trailing whitespace after a terminator always attaches to the sentence it ends, so
the boundary sits exactly at the next sentence's opener.

Only the terminator `.` can be protected; `!` and `?` always end a sentence when
followed by whitespace and an opener. A `.` at offset `i` in `t` is a **protected
dot** if any of these hold:

- **version, path, or decimal**: the bytes at `i - 1` and `i + 1` both exist and
  are both ASCII alphanumeric (a digit or an ASCII letter), as in `v1.5`,
  `main.rs`, `store_hash.rs`, `1.5`, or `a.b`.
- **two-letter initialism**: `i` is at least 3, the byte at `i - 1` is an ASCII
  letter, the byte at `i - 2` is `.`, and the byte at `i - 3` is an ASCII letter,
  protecting the trailing dot of `e.g.` and `i.e.` (their inner dot is already
  protected by the version-path-decimal rule).
- **abbreviation**: the maximal run of ASCII letters ending at `i - 1`, the word
  immediately before the dot, exactly equals one of the pinned abbreviations,
  matched case-sensitively: `etc`, `vs`, `cf`, `al`, `Mr`, `Mrs`, `Ms`, `Dr`,
  `St`, `Fig`, `No`.

### Reconstructing the prompt

Expose `reconstruct(index: &BlockIndex, prompt: &str) -> String`, the exact byte
reconstruction: concatenate, in `atomIndex` order, the prompt slice `[byteStart,
byteEnd)` of each atom, and return the result. For an index produced by `segment`
over the same `prompt`, `reconstruct` returns a string equal to `prompt`, because
the atoms tile the document with no gaps and no overlaps.

## Fixtures the tests pin

These fixtures are referenced by name in the test suite. The hash constants are
each a sixty-four-character string of a single repeated character: `A` is
sixty-four `a` characters, `B` sixty-four `b`, `C` sixty-four `c`, and `D`
sixty-four `d`. All are well-formed lowercase-hex digests.

- **BI_MIN**: a `BlockIndex` with `segVersion` = 1, one atom `{atomIndex: 0,
  contentHash: A, byteStart: 0, byteEnd: 5, lineStart: 1, lineEnd: 1}`, and no
  sub-spans. Its canonical bytes are exactly
  `{"atoms":[{"atomIndex":0,"byteEnd":5,"byteStart":0,"contentHash":"<A>","lineEnd":1,"lineStart":1}],"segVersion":1,"subSpans":[]}`
  followed by one newline; its complete envelope bytes are exactly the header
  `napl-store block-index v1 190\n` immediately followed by those canonical bytes,
  the full byte string with nothing after the payload; its object name is
  `1660deacdbb4727b6f456c87b2866dfbcbd95e00bf9eda2b6936c39fcf136d28`.
- **BI_RICH**: a `BlockIndex` with `segVersion` = 1, two atoms `{0, A, 0, 10, 1,
  2}` and `{1, B, 10, 20, 3, 3}` (in the field order atomIndex, contentHash,
  byteStart, byteEnd, lineStart, lineEnd), and two sub-spans `{parentAtomIndex: 0,
  subIndex: 0, contentHash: C, byteStart: 0, byteEnd: 5, lineStart: 1, lineEnd:
  1}` and `{parentAtomIndex: 0, subIndex: 1, contentHash: D, byteStart: 5, byteEnd:
  10, lineStart: 1, lineEnd: 2}`. Its object name is
  `e9fccb1f9979d73754a520d7622fe2bcd296e7c58193a8fadfbedea12c08c902`.
- **SEG_DOC**: the prompt string
  `---\nmodule: greeting\ndeps: []\n---\nGreet a person by name. Be warm.\n\nReturn the string.\n`.
  Segmented under `SEG_VERSION`, its block-index object name is
  `e8b2c6384b9c3e22af0d49ed99aa4a739f259f32c35035ccbd1d079990fa0e6e`; segmented
  under segmentation version 2 it keeps the same atoms and sub-spans but its name
  becomes `d7e094e7363b8eeb26302eefcaf0e6cdffda1908e296235b9312b5800e0e94e9`.
- **SEG_PROTECTED**: a single body line and a trailing newline. Its exact bytes are
  `Ship v1.5 now. Edit store_hash.rs first. See ` then
  `e.g. tests, etc. Keep ` (each ending in a space), then a single backtick byte,
  then `a.b`, then a single backtick byte, then ` literal. Fin.` and a final
  newline. Equivalently the fixture is the Rust string literal
  `"Ship v1.5 now. Edit store_hash.rs first. See e.g. tests, etc. Keep \`a.b\` literal. Fin.\n"`.
  This byte string is self-contained here and is the authority; the suite's pinned
  sub-span `text` values are derived from it, not the reverse.
- **SEG_HEADING_FENCE**: eight lines, exactly the Rust
  string literal
  `"# Title\n\nBody one. Body two.\n\n\`\`\`rust\nlet x = 1.5;\n\`\`\`\nTail here.\n"`:
  a heading atom `# Title\n\n`, a paragraph atom `Body one. Body two.\n\n`, a
  fenced-block atom whose first line is three backtick bytes then `rust`, whose
  middle line is `let x = 1.5;`, and whose last line is three backtick bytes then a
  newline, and a paragraph atom `Tail here.\n`. This byte string is self-contained
  here and is the authority; the suite's pinned atom `text` values are derived from
  it.
- **SEG_LIST**: the prompt string
  `Intro line. Second sentence.\n\n- First item here. It continues.\n- Second item.\n\nOutro.\n`.

## Test and code discipline

The frontmatter test suite is a contract, not a sketch. Each case in it is
realized by its own dedicated test function that exercises only that case, so the
number of dedicated tests is at least the number of frontmatter cases. Never fold
two or more cases into one shared test, and a single test that loops over a table
of inputs never counts as the dedicated test any of those inputs requires: such a
combined test may exist only as an extra. Cases that differ only in their input
while sharing an expected shape are still distinct cases, each owed its own
dedicated test. In particular each rejection case that expects `Malformed` (the
unknown top-level field, the missing atoms, the wrong-typed atoms, the unknown
atom-record field, the missing atom contentHash, the unknown sub-span-record
field, the wrong-typed segVersion, and the segVersion one past the u32 range),
each case that expects `MalformedHash` (the atom hash and the sub-span hash), each
case that expects `InvalidSpan` (the atom byteStart-over-byteEnd, the atom
lineEnd-under-lineStart, and the sub-span byteStart-over-byteEnd), the
`InvalidSegVersion` case, the `UnknownParentAtom` case, each case that expects
`NonSequentialAtomIndex` (the duplicated atomIndex, the skipped atomIndex, and the
reversed atom records), each case that expects `AtomsNotTiled` (the overlapping
atoms, the gapped atoms, and the first atom whose byteStart is not zero), each case
that expects `NonSequentialSubIndex` (the duplicated subIndex and the skipped
subIndex), the `SubSpanOutsideParent` case, each case that expects
`SubSpansNotTiled` (the overlapping siblings, the gapped siblings, the first sibling
whose byteStart is not its parent atom byteStart, and the last sibling whose byteEnd
is not its parent atom byteEnd), and the segVersion largest-u32 accepted case, gets its own dedicated
test whatever shared loop may also exist as an extra. Each integer-width boundary
case pins its exact literal integer in its own test: `4294967295` for the
largest-u32 segVersion accepted, and `4294967296` for the segVersion one past the
u32 range rejected as `Malformed`.

Inside a case's dedicated test, hand the code exactly the fixture that case gives,
byte for byte, and assert its pinned expectation verbatim: no shorter or more
convenient stand-in, no re-derivation of a value the case pins as a literal, and
no weakening of a pinned equality into an inequality-only or recomputed check. The
byte-pinned object cases assert their exact literals: BI_MIN canonicalizes to its
pinned bytes ending in one newline, names to
`1660deacdbb4727b6f456c87b2866dfbcbd95e00bf9eda2b6936c39fcf136d28`, and frames its
complete envelope, the header `napl-store block-index v1 190\n` immediately
followed by its canonical payload, as one whole byte string; BI_RICH canonicalizes
to its pinned bytes and names to
`e9fccb1f9979d73754a520d7622fe2bcd296e7c58193a8fadfbedea12c08c902`. Where a case
pins canonical bytes, obtain them as `store_hash::canonical_json` applied to the
serialized value and compare to the literal; where a case pins an object name,
obtain it from `block_index_object_name` and compare to the literal; where a case
pins envelope bytes, frame them through `store_hash::envelope_bytes` over the
canonical payload and assert the whole framed byte vector equals the pinned
envelope in full, header and payload together, an exact equality of the complete
bytes and never a prefix or header-only comparison. The dedicated BI_MIN envelope
test computes its expected bytes as that header concatenated with the canonical
payload and asserts equality against the entire framed envelope; any header-prefix
check is at most a separately named supplemental test and never discharges the
envelope case.

A dedicated test asserts only its own case and nothing more. The BI_MIN name test
asserts only that pinned digest, leaving the canonical-bytes shape to the case that
owns it. The verifier round-trip case builds BI_MIN, names it through
`block_index_object_name`, frames its envelope through `store_hash::envelope_bytes`
over its canonical payload, and asserts `store_hash::verify_object` returns success
carrying `store_hash::ObjectKind::BlockIndex`; it never substitutes BI_RICH. Each
round-trip-equal case builds its own named fixture, serializes it, recovers it
through `validate_block_index`, and asserts the recovered value equals the original
verbatim, never weakening that equality into a mere `is_ok` acceptance and never
substituting a lighter or neighboring fixture: the BI_MIN round-trip builds BI_MIN
and the BI_RICH round-trip builds BI_RICH.

The rejection cases construct exactly the malformed JSON the case describes, built
by taking the named fixture's JSON and applying only the one described mutation
using that mutation's exact literal tokens, and assert the pinned error variant.
The extra-key cases each insert the key named `bogus` with the integer value `1`,
exactly `"bogus": 1`, never a renamed key and never a restyled value; the unknown
top-level field inserts it at the top level of BI_MIN, the unknown atom-record
field inserts it inside BI_MIN's one atom record, and the unknown sub-span-record
field inserts it inside BI_RICH's first sub-span record, and none discharges
another. The malformed-hash cases set the named `contentHash` to exactly `"xyz"`;
the wrong-typed-segVersion case sets `segVersion` to the JSON string `"1"`; the
wrong-typed-atoms case sets `atoms` to the JSON number `1`; the zero-segVersion
case sets `segVersion` to `0`; the atom byteStart-over-byteEnd span case sets
`byteStart` to `9` and leaves `byteEnd` at `5`; the atom lineEnd-under-lineStart
span case sets `lineStart` to `4` and leaves `lineEnd` unchanged at its BI_MIN
value of `1`, touching no other field, so the mutated atom carries `lineStart` `4`
and `lineEnd` `1` and never `lineEnd` `2`; the sub-span byteStart-over-byteEnd span
case sets `byteStart` to `9` and leaves `byteEnd` at `5`; the unknown-parent case
sets the sub-span `parentAtomIndex` to `5`.

The occurrence-index rejection cases each start from BI_RICH and apply their one
described mutation with its exact literal token, and each is its own dedicated
test asserting its pinned variant. The duplicated-atomIndex case sets the second
atom's `atomIndex` to `0`; the skipped-atomIndex case sets the second atom's
`atomIndex` to `2`; the reversed-atom-records case reverses the order of the two
atom records in the `atoms` array; each expects `NonSequentialAtomIndex`. The
overlapping-atoms case sets the second atom's `byteStart` to `8` and the
gapped-atoms case sets the second atom's `byteStart` to `12`; each expects
`AtomsNotTiled`. The first-atom-untiled case sets the first atom's `byteStart` to
`2`, leaving no other field touched, and expects `AtomsNotTiled`. The duplicated-subIndex case sets the second sub-span's `subIndex`
to `0` and the skipped-subIndex case sets the second sub-span's `subIndex` to `2`;
each expects `NonSequentialSubIndex`. The outside-parent case sets the second
sub-span's `byteEnd` to `25`, past its parent atom's `byteEnd` of `10`, and expects
`SubSpanOutsideParent`. The overlapping-siblings case sets the second sub-span's
`byteStart` to `3` and the gapped-siblings case sets the second sub-span's
`byteStart` to `7`; the first-sibling-untiled case sets the first sub-span's
`byteStart` to `2`, leaving no other field touched; the last-sibling-untiled case
sets the second sub-span's `byteEnd` to `8`, leaving no other field touched; each
of these four expects `SubSpansNotTiled`. None of these discharges another: they
share a variant only by class and differ in the exact literal each pins.

Each segmentation case builds the exact prompt its fixture names and asserts every
value the case pins, transcribed verbatim. For a case that pins a list of atoms,
the dedicated test asserts, for each atom in order, its `atomIndex`, `byteStart`,
`byteEnd`, `lineStart`, and `lineEnd`, that the prompt slice `[byteStart, byteEnd)`
equals the pinned `text`, and that the atom's `contentHash` equals
`hash::content_hash` of that same `text`; it also asserts the atom count equals the
number of atoms listed. For a case that pins a list of sub-spans, the dedicated
test asserts, for each sub-span in order, its `parentAtomIndex`, `subIndex`,
`byteStart`, and `byteEnd` (and its `lineStart` and `lineEnd` where the case lists
them), that the prompt slice equals the pinned `text`, and that its `contentHash`
equals `hash::content_hash` of that `text`; where the case pins a `sub_span_count`
or `atom_count` it asserts that too. The `text` literal is transcribed exactly,
every space and newline included, and the `contentHash` is asserted by comparison
to `hash::content_hash` of that `text`, never by a copied hex literal. A
reconstruction case asserts `reconstruct(index, prompt)` equals the prompt exactly.
An `object_name` case asserts `block_index_object_name` of the segmented index
equals the pinned digest literal.

The segmentation version case for SEG_DOC segments the same prompt under
segmentation version 2, asserts its `segVersion` is 2, asserts its `atoms` and
`subSpans` equal those from segmenting under `SEG_VERSION` (same spans and same
hashes), and asserts its object name is the pinned version-two digest, distinct
from the version-one digest; it never keeps the version-one `segVersion` value 1.
The protected-span and boundary cases each hand the code exactly the `prompt`
string its frontmatter case pins, byte for byte, and never a different or more
convenient illustrative string; inventing a stand-in prompt that merely exercises
the same rule does not discharge the case and leaves it untested. The exact
prompts are, verbatim: the backticked-span case uses `Call `a.b.c` now. Done.\n`
and asserts its two sub-spans `Call `a.b.c` now. ` and `Done.\n`; the
version-number case uses `Use v1.5 here. Stop.\n` and asserts `Use v1.5 here. ` and
`Stop.\n`; the file-path case uses `Edit main.rs now. Stop.\n` and asserts
`Edit main.rs now. ` and `Stop.\n`; the `e.g.` case uses `See e.g. this. Next one.\n`
and asserts `See e.g. this. ` and `Next one.\n`; the `i.e.` case uses
`Use i.e. that. Next one.\n` and asserts `Use i.e. that. ` and `Next one.\n`; the
`etc.` case uses `Foo, etc. bar baz.\n` and asserts its single conservative
sub-span `Foo, etc. bar baz.\n` and never a two-way split; the plain two-sentence
case uses `A cat sat. A dog ran.\n` and asserts `A cat sat. ` and `A dog ran.\n`;
the digit-opener case uses `Item one. 2 is next.\n` and asserts `Item one. ` and
`2 is next.\n`. A test built on any other prompt string, such as a re-worded
sentence chosen to illustrate the rule, is at most a separately named supplemental
test and never stands in for the pinned case.

SEG_PROTECTED owns two dedicated tests, not one: one asserts its `atom_count` is
exactly 1 alongside its four pinned sub-spans, and a separate dedicated
reconstruction test asserts `reconstruct(index, SEG_PROTECTED)` equals the whole
SEG_PROTECTED prompt exactly. The empty-prompt case asserts no atoms, no sub-spans,
and that the returned `segVersion` is 1; the single-newline case asserts one blank
atom and no sub-spans; the unterminated-line case uses exactly the prompt
`Hello there.` and asserts one atom `Hello there.` and one conservative sub-span
`Hello there.` equal to it.

Closing mandate on one-to-one case fidelity. Every case in the frontmatter test
suite above, without exception, is realized by exactly one dedicated test that
hands the code that case's own fixture with its literal values copied verbatim from
the case, and asserts that case's own pinned expectation, neither narrower nor
recomputed. A test that inspects a different or narrower property than its case
declares, that swaps in a lighter or neighboring fixture, that weakens a pinned
equality into an `is_ok` or inequality-only check, or that reuses a sibling case's
values, does not discharge the case and leaves it untested. Two cases that share a
shape but differ in a fixture value or in the property asserted are two separate
cases, each owed its own verbatim test: the atom-hash rejection never discharges
the sub-span-hash rejection, the atom-span rejections never discharge each other,
the BI_MIN round-trip never discharges the BI_RICH round-trip, and a version-number
protected case never discharges a file-path protected case. Supplemental tests
beyond the suite are named for what they add and are never counted as, nor
substituted for, any suite case's dedicated test. The number of dedicated tests is
therefore at least the number of frontmatter cases, and each case above is
discharged by its own verbatim test.

Write no explanatory line or block comments in the generated code, and no doc
comment on any private item. The crate keeps its module-level `//!` summary. Every
public type, every public enum variant, and every public function carries a `///`
doc comment restating its contract; a public struct field carries a `///` doc
comment only where its name alone does not convey the contract, and simply named
fields may carry none. The private helper functions and private constants of this
module carry no doc comment. Beyond the module summary and these public-item doc
comments the code carries no commentary of any kind.
