# Store object hashing: the typed envelope and the read verifier

This module defines the lowest layer of the NAPL content-addressed store: how an
object's bytes are framed into a typed, versioned, length-prefixed envelope, how
that envelope is named by its SHA-256, the canonical JSON encoding every
non-blob object payload obeys, and the read verifier that validates an object's
bytes against its name before any consumer trusts them. It is pure: no
filesystem, no I/O, no clocks, no randomness, and no dependency on any other
project module. Bring in `serde_json` for JSON values and the `sha2` crate for
SHA-256; do not reimplement SHA-256 and do not substitute a different SHA-256
crate.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and
owned by the toolchain, leave it alone. Create this module as its own member
crate in a subdirectory named `store_hash/`: `store_hash/Cargo.toml` (package
name `store_hash`) and `store_hash/src/lib.rs`. Touch nothing outside
`store_hash/`. Ensure `cargo test` passes from the workspace root before
finishing.

## The store-wide hash format version

Expose the public constant `pub const HASH_FORMAT_VERSION: u32 = 1`, the
store-wide hash format version. Its name is `HASH_FORMAT_VERSION` and its type is
`u32`. It is baked into every object's envelope, so it is part of every object's
name. It is store-wide: one value for the whole store, never per object or per
kind.

## Object kinds

Expose a public enum `ObjectKind` (deriving `Debug`, `Clone`, `Copy`,
`PartialEq`, and `Eq`) with exactly these variants and wire tokens:

- `Blob` renders as `blob`
- `BlockIndex` renders as `block-index`
- `Tree` renders as `tree`
- `ModuleState` renders as `module-state`
- `Event` renders as `event`
- `Snapshot` renders as `snapshot`

Render a kind to its wire token through the inherent method `as_wire(self) ->
&'static str`, and parse a wire token back into a kind through the inherent
associated function `from_wire(token: &str) -> Option<ObjectKind>`, which yields
`None` for any token not in this exact set. Use these two inherent methods with
exactly these names; do not implement the `Display` or `FromStr` traits for this
purpose. A wire token never contains a space; it may contain a hyphen
(`block-index`, `module-state`).

Only `Blob` carries raw payload bytes. Every other kind carries a canonical JSON
payload (see below); this distinction is what the read verifier enforces.

## The envelope

An object's bytes are its full envelope, never bare payload. The envelope is the
concatenation, in order, of:

- the literal ASCII magic `napl-store`
- a single space
- the kind's wire token
- a single space, then the ASCII letter `v`, then the hash format version as
  minimal decimal digits (the value `1`)
- a single space
- the payload's length in bytes, as minimal decimal ASCII digits (no leading
  zeros; the single digit `0` for an empty payload)
- a single newline byte (`\n`, `0x0A`)
- the payload bytes, verbatim

So a blob whose payload is the two bytes `hi` has the envelope bytes
`napl-store blob v1 2\nhi`, and an empty blob has the envelope bytes
`napl-store blob v1 0\n`. Expose the function `envelope_bytes(kind: ObjectKind,
payload: &[u8]) -> Vec<u8>`, returning the envelope bytes. The payload is copied
in verbatim: its bytes are never re-encoded, escaped, or altered, and it may
contain spaces, newlines, or arbitrary binary.

Because the kind and version sit inside the envelope, and therefore inside the
name, an identical payload framed under two different kinds produces two
different names, and the same payload under a future version would too.

## Object naming

Expose the function `object_name(kind: ObjectKind, payload: &[u8]) -> String`,
returning the object's name: the SHA-256 digest of the envelope bytes, encoded
as a lowercase hexadecimal string. The name is always 64 characters, each a
lowercase hex digit
(`0` through `9`, `a` through `f`), with no uppercase. For example, the blob
whose payload is `hi` is named
`29757fd72ed1d3f68debb794c6ce43b16f16de6b2256c504cd7caff92b40c4da`. This must
match exactly what a standard SHA-256 implementation produces over the envelope
bytes.

## Canonical JSON

Every object kind other than `Blob` serializes its payload as canonical JSON.
Expose the function `canonical_json(value: &serde_json::Value) -> Vec<u8>`,
returning its canonical encoding, defined as:

- UTF-8 bytes.
- Object keys sorted, recursively at every level, in ascending lexicographic
  order of their UTF-8 bytes. Sort the keys explicitly inside this function
  rather than relying on any map type's iteration order, so that a
  `preserve_order` feature enabled elsewhere in the workspace can never change
  the output.
- Compact: no insignificant whitespace anywhere, so a comma or a key-value colon
  is never followed or preceded by a space, and the whole value is a single line
  with no embedded formatting newlines.
- Scalars, numbers included, are emitted exactly as `serde_json`'s compact
  serializer renders them; this function applies no separate number
  normalization, so a caller who needs two numerically equal values to
  canonicalize identically is responsible for supplying them in the same form.
- Exactly one trailing newline byte (`\n`, `0x0A`) appended after the value.

So the value `{"b":1,"a":2}` encodes to the bytes `{"a":2,"b":1}\n`. This
canonical form is what makes a JSON object's bytes, and therefore its name,
independent of the key order or whitespace of whatever produced the value.

## The read verifier

Before any consumer trusts an object read from the store, it passes the object's
claimed name and its raw bytes through the verifier. Expose the function
`verify_object(name: &str, bytes: &[u8]) -> Result<VerifiedObject, VerifyError>`.
On success it returns the public struct `VerifiedObject` with public fields `kind:
ObjectKind` and `payload: Vec<u8>` (the struct deriving `Debug`, `Clone`,
`PartialEq`, `Eq`), carrying the parsed kind and the payload bytes. On failure it
returns the typed error enum below.

The verifier performs these checks in exactly this order, returning the first
failure it encounters, so that each failure mode is reachable independently:

1. **Envelope well-formedness.** Locate the first newline byte. If there is
   none, the bytes are not an envelope: fail as `MalformedEnvelope`. Everything
   before that first newline is the header; everything after it is the payload.
   The header bytes must be valid UTF-8; a header that is not valid UTF-8 fails
   as `MalformedEnvelope`. This UTF-8 requirement is part of well-formedness, so
   a non-UTF-8 byte anywhere in the header, including inside the kind token, is a
   malformed envelope and never reaches the kind check. Split the header on
   single space bytes; it must yield exactly four fields. The first field must be
   exactly `napl-store`. The third field must be the letter `v` followed by a
   non-empty run of ASCII decimal digits in minimal form: no leading zeros, the
   lone digit `0` being the only run that may begin with `0`. The fourth field
   must be a non-empty run of ASCII decimal digits in that same minimal form, and
   must fit in a `u64`; a length digit run too large to fit `u64` fails here as
   `MalformedEnvelope`, and no fabricated byte count is ever produced or reported
   for it. Any deviation fails as `MalformedEnvelope`.
2. **Kind.** Parse the second header field as an `ObjectKind` wire token. A token
   outside the known set fails as `UnknownKind`.
3. **Version.** Parse the minimal-decimal digits after the `v` in the third
   field as a `u64`. Any value other than the store-wide hash format version,
   including a digit run too large to fit `u64`, fails as `UnsupportedVersion`.
4. **Declared length.** Interpret the fourth field as the declared payload byte
   count, a `u64` already confirmed minimal and in range in step 1. If it does
   not equal the actual number of payload bytes (also taken as a `u64`), fail as
   `LengthMismatch`, carrying both the declared and the actual counts.
5. **Name.** Compute the SHA-256 of the whole envelope bytes as lowercase hex. If
   it does not equal the supplied name, fail as `HashMismatch`.
6. **Canonical payload.** If the kind is not `Blob`, the payload must be
   canonical JSON: parsing the payload bytes as a JSON value and re-encoding that
   value through the canonical JSON function must reproduce the payload bytes
   exactly. If the payload does not parse as JSON, or the re-encoding differs by
   even one byte (unsorted keys, stray whitespace, a missing or extra trailing
   newline), fail as `NonCanonicalJson`. A `Blob` payload is raw bytes and is
   never subjected to this check; a blob of arbitrary non-JSON binary verifies
   successfully once its name matches.

On success the returned kind and payload let the caller decode the object
without reparsing the envelope. The error enum is named `VerifyError` and has one
variant per failure mode above: `MalformedEnvelope`, `UnknownKind`,
`UnsupportedVersion`, `LengthMismatch` carrying the declared and actual byte
counts (both `u64`), `HashMismatch`, and `NonCanonicalJson`. It derives `Debug`,
`Clone`, `PartialEq`, and `Eq`.

## Rendering a verification failure

Implement `std::fmt::Display` for `VerifyError` so a consumer can render a
verification failure as a bare, human-readable message that carries no `Debug`
artifacts: no variant name, no quotes, and no braces. Each variant renders exactly
one deterministic line. `MalformedEnvelope` renders `malformed object envelope`.
`UnknownKind` renders `unknown object kind`. `UnsupportedVersion` renders
`unsupported store format version`. `LengthMismatch` renders `object length
mismatch: declared {declared} bytes, actual {actual} bytes`, interpolating its two
byte counts as plain decimals in that order. `HashMismatch` renders `object hash
does not match its name`. `NonCanonicalJson` renders `object payload is not
canonical JSON`. This addition is purely additive: the `Debug` derive is retained
for the test assertions that pin variant equality, and `ObjectKind` keeps its
standing prohibition on a `Display` impl. The `Display` impl and its `fmt` method
carry no doc comment, matching the crate's existing trait-impl style.

## Test and code discipline

The frontmatter test suite is a contract, not a sketch. Each case in it is
realized by its own dedicated test function that exercises only that case, so the
number of dedicated tests is at least the number of frontmatter cases. Never fold
two or more cases into one shared test, and a single test that loops over a table
of inputs never counts as the dedicated test any of those inputs requires: such a
combined test may exist only as an extra. Cases that differ only in their input
while sharing an expected value are still distinct cases, each owed its own
dedicated test: the two envelope-shape cases (the two-byte blob and the empty
blob) get one test each, and every case that expects `MalformedEnvelope` (bytes
that are not an envelope at all, a header with no payload newline, a non-UTF-8
byte in the kind token, a leading-zero version, a leading-zero length, and a
length too large for u64) and every case that expects `UnsupportedVersion` gets
its own dedicated test, whatever shared loop may also exist as an extra.

Inside a case's dedicated test, hand the code exactly the fixture that case
gives, byte for byte, and assert its pinned expectation verbatim: no shorter or
more convenient stand-in, no re-derivation of a value or object the case pins as
a literal, and no weakening of a pinned equality into an inequality-only or
recomputed check. Where a case pins a `name`, pass exactly that name string,
whether it is the all-zeros placeholder several rejection cases use or a specific
digest such as the length-mismatch case's, never an arbitrary word and never
normalized to zeros. Where a case pins `bytes`, verify those exact bytes and never
substitute a re-derived object or a different kind: the canonical-json accept
case verifies the pinned snapshot envelope
`napl-store snapshot v1 14\n{"a":2,"b":1}\n` under its pinned name, and the
hash-mismatch case verifies the pinned bytes `napl-store blob v1 2\nhi` under its
all-zeros name. Where a case describes its bytes in prose rather than as a
literal (the non-UTF-8 kind token), construct exactly the bytes it describes.

So the unknown-kind case frames the exact token `frobnicate`, the lowercase-hex
case uses payload `anything`, the non-JSON blob case uses payload ` not json {`,
the not-an-envelope case uses bytes `not-an-envelope`, the no-payload-newline
case uses its exact bytes `napl-store blob v1 2 hi`, the length-too-large case
uses the digit run `999999999999999999999`, the freshly-built-blob verify case
passes its pinned name
`29757fd72ed1d3f68debb794c6ce43b16f16de6b2256c504cd7caff92b40c4da`, and the
unsorted-keys case uses the snapshot envelope bytes
`napl-store snapshot v1 14\n{"b":1,"a":2}\n` against `NonCanonicalJson`, each in
its own test. The pinned digests are asserted
verbatim: the empty-blob digest
`588ecb60283f38e891a374bef0c39523cabb9a6b49d1d6e8f5605b799f0eda59`, the two
different names for payload `X` under `blob`
(`d11071939b166fd9bb74e2937789b0c7b224fd56d341024d34729dfe9c521073`) and under
`snapshot` (`88bb4c116d992830f1d7a387af00aaaa660e4f9e6482f0f33c1bf5dbeabbbdcc`),
and the snapshot envelope bytes `napl-store snapshot v1 14\n{"a":2,"b":1}\n` with
its digest `4a8a7b1b5f14247c9d31bd887c545c831518d4cdb0fa5694b3cfcbeb21446fe4`.
A dedicated test asserts only its own case and nothing more: the blob-name case
for payload `hi` asserts only the pinned digest equality, leaving the
sixty-four-lowercase-hex shape to the `anything` case that owns it, and the
canonical-json case asserts only that `{"b":1,"a":2}` canonicalizes to
`{"a":2,"b":1}\n`. Any further name-shape or canonicalization fixture, such as
nested objects, arrays, null, or escaped strings, lives in its own separately
named supplemental test rather than riding along inside a suite case's test.
Additional tests beyond this suite are welcome once every case has its dedicated
test, but they never replace or subsume a suite case.

Beyond the suite, one dedicated supplemental test per `VerifyError` variant
asserts that variant's exact `Display` line verbatim through `to_string()`:
`MalformedEnvelope` renders `malformed object envelope`, `UnknownKind` renders
`unknown object kind`, `UnsupportedVersion` renders `unsupported store format
version`, `HashMismatch` renders `object hash does not match its name`,
`NonCanonicalJson` renders `object payload is not canonical JSON`, and a
`LengthMismatch` constructed with declared `5` and actual `9` renders
`object length mismatch: declared 5 bytes, actual 9 bytes`. Each of these six is
its own dedicated test asserting only its own line, and none replaces or subsumes
a suite case.

Write no explanatory line or block comments in the generated code. Doc comments
restating this prompt's contract on public items are the only commentary the
code carries; there are no other comments of any kind.
