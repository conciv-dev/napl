# SPIKE: Tree-sitter Rust surface extraction vs syn

Question: can a declarative tree-sitter query extract Rust public API surfaces with
rustc-grade fidelity, so that "supporting a language = a data package (pinned grammar +
surface query + constraints)" holds without core changes?

Method: one Rust crate, two binaries that share every line of normalization, ordering,
and serialization code. The ONLY difference between them is the parser.

- `reference` uses `syn` 2.x (the same parser front-end rustc-adjacent tooling uses).
- `candidate` uses `tree-sitter` + `tree-sitter-rust`, driven by a declarative `.scm`
  query (`src/surface.scm`) plus glue.

Both emit the same canonical surface record: for every `pub` item reachable from the file
root, a normalized signature with `pub` fields, enum variants, and trait associated items
as children; top-level items sorted by (kind, name, sig); members in declaration order;
serialized as stable pretty JSON. Visibility below `pub` (`pub(crate)`, `pub(super)`,
inherited) is excluded. Item bodies are stripped; the signature is the source span from the
item keyword to the body or semicolon, whitespace-collapsed. Because the normalizer is
shared, a byte-identical result means the two parsers delineated the same structural
boundaries; a divergence is a real structural disagreement, not a formatting artifact.

Corpus: all 83 `*.rs` files under
`/Users/omrikatz/Public/web/human-language/src/.napl/src/rust/*/src/` (75 `lib.rs` crate
roots plus 8 included `tests.rs` files). 1347 surface records extracted across the corpus.
The repository was read-only throughout: no edits, no gens, no git, no store writes
(`git status` on the corpus path is clean).

## Grammar pin

Two pins were measured. Glue code is byte-identical between them; only Cargo.toml versions
differ.

- Pin A (first honest attempt): `tree-sitter` 0.24.7, `tree-sitter-rust` 0.23.3, grammar ABI 14.
- Pin B (refinement): `tree-sitter` 0.25.10, `tree-sitter-rust` 0.24.2, grammar ABI 15.

## Agreement rate

| Pin | Grammar | Byte-identical | Candidate failures | Divergences among parsed files |
|-----|---------|----------------|--------------------|--------------------------------|
| A | rust 0.23.3 (ABI 14) | 74/83 | 9 | 0 |
| B | rust 0.24.2 (ABI 15) | 83/83 | 0 | 0 |

On both pins, every file that tree-sitter parsed without error produced a surface
byte-identical to syn. There were zero signature mismatches, zero missing items, zero extra
items, and zero ordering divergences on any successfully parsed corpus file. The entire
agreement gap on Pin A is the 9 hard parse failures below, not silent surface drift.

## Divergences, classified

### D1. `&raw` as an ordinary variable borrow (Pin A only): GRAMMAR VERSION LIMITATION, fixed

All 9 Pin A failures share one cause. The corpus contains 27 uses of a local variable named
`raw` borrowed as `&raw` (for example `Some(raw) => parse_map(&raw)`). `raw` is a weak
keyword that only introduces a raw borrow when followed by `const`/`mut`; syn treats it
correctly as an identifier otherwise. Grammar 0.23.3 speculatively enters the raw-borrow
production on seeing `&raw` and emits ERROR nodes when neither keyword follows. This poisons
`has_error` for the whole file even though every occurrence is inside a function body and
never touches the public surface.

Verdict: grammar version limitation, not fundamental. Pin B (grammar 0.24.2) parses all 27
cases cleanly and the 9 files become byte-identical. The fix required no glue change, only a
version bump in the data package. This is the "targets are data" thesis demonstrated
literally: a language-support regression was closed by advancing the pinned grammar, with the
core extractor untouched.

### D2. `#[eq?]` predicate not enforced by the Rust binding: QUERY/GLUE, resolved

First honest attempt leaked `pub(crate)` and `pub(super)` items (functions and named fields)
into the surface. Root cause: the Rust `tree-sitter` binding's `QueryCursor::matches` does
NOT automatically enforce standard text predicates such as `(#eq? @vis "pub")`. The predicate
in the `.scm` is descriptive only; the host must re-check the captured `@vis`/`@fvis` node
text. The refinement adds that check (three lines). This is the one genuine limit on "how
much lives in the query": visibility filtering is expressed declaratively in the query but
must be re-asserted in glue. Once enforced, `pub(crate)`/`pub(super)`/inherited are correctly
excluded.

### D3. Tuple-struct fields have no per-field node: GRAMMAR REPRESENTATION, worked around in glue

`struct T(pub u32, pub(crate) u32, String)` parses to an `ordered_field_declaration_list`
whose children are a flat sequence of `(visibility_modifier)? type:` slots, with no discrete
node wrapping each field. The query therefore cannot select tuple pub-fields declaratively
(there is nothing per-field to match or predicate on). Named struct fields, by contrast, are
first-class `field_declaration` nodes and are selected declaratively. The refinement extracts
tuple fields positionally in glue (index counts every type slot; a field is public when its
immediately preceding sibling is a `pub` visibility modifier). After this, tuple structs are
byte-identical.

Verdict: grammar representation asymmetry, not a blocker. It does mean tuple pub-field
selection lives in code, not in the query.

## Hostile fixtures

`fixtures/hostile.rs` exercises, in one file: `pub use` single/group/rename/`as` chains;
`pub(crate)` vs `pub(super)` vs `pub` vs inherited; generics with `where` clauses (lifetimes,
type params, const generics); a trait with an associated type, associated const, required
method, defaulted method, and generic method with its own `where`; a `dyn Fn` type alias;
tuple, unit, and named structs; an enum with unit/tuple/struct/discriminant/generic variants;
two `#[cfg]`-gated functions with the same name (both retained, since neither parser evaluates
cfg); `macro_rules!`; doc comments and `#[doc]` attributes; raw identifiers (`r#match`,
`r#type`); a `pub mod` with recursion into its public items and exclusion of its private ones;
a private `mod` whose `pub fn` is correctly unreachable; and an `impl` block whose method is
correctly excluded from the type surface.

Result on both grammar pins after refinement: BYTE-IDENTICAL to syn. Raw identifiers,
`pub use` rename targets, const generics, and where-clauses all matched exactly.

## Determinism

Candidate run twice per file over the whole corpus, byte-compared: 0/83 nondeterministic on
both pins. Tree-sitter extraction is deterministic.

## Malformed input

`fixtures/malformed.rs` (unclosed struct, missing commas) and `fixtures/truncated.rs`
(signature cut mid-token) both make the candidate exit with code 2 and the message
"tree-sitter parse produced ERROR nodes (has_error=true) ...". The extractor gates on
`root.has_error()` and refuses to emit a partial surface. There is no silent truncation: a
broken file fails loudly rather than returning a plausible-looking subset. syn also rejects
both. Note the tension this creates with D1: the same strict gate that guarantees no silent
truncation also rejected the 9 valid `&raw` files on Pin A, because tree-sitter localizes a
body-level parse error but the gate is file-global.

## Budget

Full corpus (83 files, 1,478,132 bytes), parse plus extract, best of 10 passes, query
compiled once:

- Pin A (grammar 0.23.3): 181.6 ms total, 2.19 ms/file average.
- Pin B (grammar 0.24.2): 220.8 ms total, 2.66 ms/file average.

Both are well under the 1-second target, by roughly 4.5x. (An earlier measurement of 284 ms
was inflated by recompiling the query on every call; caching the compiled query is the
correct configuration and is what the numbers above reflect.)

## How much lives in the query

`src/surface.scm` is 53 lines / 11 item patterns and expresses the full selection intent:
which node kinds are surface items, which captures are their name/body/visibility, and (for
named fields) pub-field selection. The glue (`src/candidate.rs`, 468 lines) does span
arithmetic (keyword-to-body boundaries per kind), parent-child attachment, tuple-field
positional handling (D3), visibility predicate enforcement (D2), `pub use` tree flattening,
and `pub mod` recursion. The declarative query owns "what is a surface item"; the glue owns
"where does each item's signature begin and end, and how are members attached." The parts
that could not be pushed into the query are exactly D2 (binding does not enforce predicates)
and D3 (grammar gives tuple fields no node to match).

## Final verdict

TREE-SITTER VIABLE WITH CAVEATS.

On a corpus of 83 real production Rust modules, a pinned tree-sitter grammar plus a 53-line
declarative query plus deterministic glue reproduced syn's public API surface byte-for-byte
on 100% of files that the grammar parses, with zero structural divergences and zero
nondeterminism, in under a quarter second, and failed loudly (never silently) on malformed
input. The single language-support regression found (`&raw` local borrows) was a grammar
version defect closed by bumping the pinned grammar with no extractor change, which is the
strongest possible evidence for "targets are data."

Caveats the spec must absorb:

1. The public surface must be defined syntactically. Tree-sitter does no name or type
   resolution, so a `pub use` re-export resolves to its written path, not to the definition
   it points at, and "reachable from crate root" is a single-file, syntactic notion. syn was
   held to the same syntactic definition for a fair comparison; if the spec needs true
   cross-crate re-export resolution or cfg evaluation, neither this candidate nor a plain syn
   pass provides it, and that work lives above the parser regardless of engine.

2. The `.scm` predicate (`#eq?`) is not self-enforcing under the Rust binding. Visibility
   filtering must be re-checked in host code. A "targets are data" design should treat the
   query as a selection hint that the runtime validates, not as a sealed filter.

3. Tuple-struct pub fields cannot be selected declaratively (no per-field node); their
   extraction is positional glue. Any surface schema that includes tuple fields carries this
   small piece of language-specific code, not data.

4. The `has_error` gate is file-global while tree-sitter errors are local. This is correct
   for the safety property (no silent partial surface) but means a body-level construct the
   pinned grammar cannot parse rejects the whole file. Grammar currency is therefore a hard
   dependency: the pin must track the language edition the corpus actually uses. A future
   refinement could scope the gate to error nodes that intersect surface spans, trading some
   of the loud-failure guarantee for resilience to body-only grammar gaps; that trade should
   be a conscious spec decision, not a default.
