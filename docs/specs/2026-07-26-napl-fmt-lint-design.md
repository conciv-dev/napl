# napl fmt and napl lint

Date: 2026-07-26. Status: rev 1 (Fable-authored, unreviewed). Issue: #29. Prompt-only features (the deliverable is .napl modules plus conformance scenarios). Distinct from issue #12, which formats GENERATED output; these operate on `.napl` prompt documents themselves.

## Foundation

Both commands are consumers of the pinned napl AST (astVersion 1, `2026-07-24-napl-ast-docs-design.md` Part 1) and sequence AFTER the AST parser lands. Both are deterministic — no model invocation, pure given/expect-testable cores with thin IO seams (`fmt_core`/`lint_core` + command IO), following the established core/io split.

## napl fmt

Canonical formatting of prompt documents, conservative by construction:

- **Recognized constructs only.** Canonicalization applies to what the astVersion-1 grammar recognizes: frontmatter emitted via the pinned YAML writer discipline (schema key order, minimal quoting); ATX headings with single `#`-space; one blank line between blocks; list markers normalized (`-` for bullets, `1.` ordinal-literal for ordered), indentation two spaces per depth; fences normalized to backticks with preserved info string; trailing whitespace stripped; LF endings; single trailing newline.
- **Unrecognized constructs pass through byte-verbatim.** Anything the grammar parses as literal paragraph text (HTML, tables, block quotes, setext, indented code…) is re-emitted exactly, including its internal whitespace. fmt must never change the meaning of a document under the pinned grammar; the round-trip property `parse(fmt(x)) ≡ parse(x)` (structural equality modulo coordinates) is a pinned conformance property, alongside idempotency `fmt(fmt(x)) == fmt(x)`.
- **Code fence interiors are untouchable**, byte-verbatim always.
- CLI: `napl fmt [paths…]` (default: all corpus prompts) rewrites in place; `--check` writes nothing, lists unformatted files, exit 1 if any. Exit 0 clean/formatted, 1 check-diff or lint-blocking parse problem, 2 usage.

**Staleness is honest, not special-cased.** A fmt write is an ordinary prompt edit: the prompt hash changes and the module goes stale like any hand edit; attribution/mapl line bindings re-derive at the next gen. No machinery pretends a formatted prompt is the same prompt. Consequence for adoption: run corpus-wide `napl fmt` immediately before a regen-all boundary (the store campaign's fixpoint regen-all is the natural moment), where re-derivation is happening anyway and formatting costs zero extra. Day-to-day, `--check` in the standing verification set keeps drift from accumulating.

## napl lint

Deterministic prompt hygiene diagnostics; no LLM judgment in v1. Rules, each with a stable id, severity, and line range:

- `frontmatter/schema` (error): strict-parse failures, unknown keys, malformed target/dep entries — the same validation gen performs, surfaced without running gen.
- `structure/unclosed-fence` (error): fence open without close (the grammar tolerates it; lint flags it).
- `structure/list-depth` (warning): list nesting beyond the grammar's depth 3.
- `structure/setext-heading`, `structure/html`, `structure/table` (warning): constructs the grammar does not recognize and renders as literal text — almost always authoring mistakes.
- `structure/duplicate-heading` (warning): identical heading text at the same level.
- `deps/undeclared-mention` (warning): a module name matching the corpus roster appears in prose but not in declared deps; `deps/unmentioned-declaration` (warning): a declared dep never mentioned in the body. Both heuristic, hence warnings.
- `hygiene/trailing-whitespace`, `hygiene/crlf`, `hygiene/tab-indent` (warning): fixable by fmt; lint points at fmt.

CLI: `napl lint [paths…] [--json]`; exit 0 no errors, 1 any error-severity finding, 2 usage. Warnings never gate. `--json` emits via the pinned-bytes JSON writer discipline for tooling. Rule set growth is versioned (`lintVersion` in JSON output); rules are added as warnings first and promoted to errors only with a corpus-clean sweep in the same change.

Neither command gates gen in v1; both are standalone. Wiring lint errors into gen pre-flight is a possible follow-up once the rule set has soaked, decided then, not now.

## Conformance

Scenario families: fmt idempotency and parse-equivalence over a corpus of representative + adversarial documents (CRLF, BOM, unrecognized constructs, unclosed fence, deep lists, fence-interior traps); fmt --check exit behavior; byte-pinned formatted outputs for the representative set; per-rule lint fixtures (one positive, one negative each); lint --json golden; exit-code matrix for both commands. Self-host regen discipline applies to the new modules as standard.

## Sequencing

AST parser (#14 Part 1) → fmt_core/lint_core scenarios → prompts → CLI seams. Queues in the prompt-only lane behind the store campaign; corpus-wide first fmt run lands at the regen-all boundary as above.

## Non-goals

- Formatting generated output (#12), semantic/LLM lint rules, auto-fix in lint (fmt is the fixer), editor integration (LSP diagnostics can consume lint later), gating gen.
