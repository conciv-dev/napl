# Rendered NAPL document view on the site

Date: 2026-07-26. Status: rev 1 (Fable-authored, unreviewed). Issue: #10. Companions: `2026-07-24-napl-ast-docs-design.md` (the AST this consumes), `2026-07-24-doc-site-design.md`.

## Goal

Render a `.napl` body as a typeset document — headings, lists, fences — with live layers driven entirely by compilation truth: per-sentence attribution on hover, mapl margin annotations, directive rendering, inline drift. Nothing is authored by hand; every interactive affordance derives from toolchain output.

## Input contract

The view consumes exactly four inputs, all products of the toolchain:

1. **`NaplDocument`** (astVersion 1, the pinned grammar from the AST design): frontmatter + blocks (Heading, Paragraph{spans, sentences}, List, CodeFence, ThematicBreak) with raw-byte and 1-based line coordinates. Produced by `@napl-lang/wasm` `parseDocument`.
2. **Attribution document** (v2 layout) for the module/target: line-range slices linking prompt lines to generated regions.
3. **Mapl entries**: `{kind, promptLines, text}` machine-layer records.
4. **Drift report** (when present): the module's drift diff mapped to prompt line ranges where the drift is prompt-side, plus a module-level drifted flag for code-side drift.

The view is a pure function of these inputs. It never re-parses prompt text itself and never fabricates a layer when its input is absent — a missing attribution document means no hover layer, not a placeholder.

## Rendering

- One React component tree mapping AST nodes to semantic HTML: Heading→`h2..h6` (page title owns h1), Paragraph→`p`, List→`ul`/`ol`, CodeFence→the site's existing code block component with the fence's info string, ThematicBreak→`hr`. Spans map Text/Emphasis/Strong/InlineCode to text/`em`/`strong`/`code`.
- Every block element carries its AST line range (`data` on the element is acceptable here for the layer join; e2e still locates by role/text per the e2e contract).
- Sentences render as `span` wrappers inside paragraphs using the AST's display-only sentence ranges. Sentence spans are the hover targets for attribution.
- Frontmatter renders as a collapsed summary section (module name, targets, deps), not raw YAML.
- Unrecognized constructs are already literal paragraph text in the AST; the view renders them as such (guarantee inherited from the parser, nothing to do).
- Styling: Tailwind + existing site tokens only (no new .css files); any controls (layer toggles, popovers) use shadcn base-ui components.

## Layers

All joins are line-range intersection against block/sentence line ranges, the same documented over-attribution semantics the AST design pins for sentence joins.

- **Attribution hover**: hovering a sentence highlights it and shows a popover naming the generated regions its attribution slices own (file + line ranges, gen ordinal). Where line granularity cannot distinguish sibling sentences (two sentences sharing a line), the whole line's sentence set highlights together — coarsening is honest, mirroring the store design's attribution-intersection rule. No hover data → layer absent.
- **Mapl margins**: each mapl entry renders as a margin marker aligned to the first rendered block intersecting its promptLines; marker kind is visually distinguished (note vs other kinds); clicking/focusing opens the entry text. Multiple entries on one block stack.
- **Directive rendering**: directive lines (the grammar's recognized directive forms) render as distinct chips inline rather than plain prose.
- **Inline drift**: prompt-side drift ranges render with a drift treatment on the affected blocks plus a document-level banner; code-side-only drift renders the banner alone ("generated output has drifted; prompt view shows last-good truth" — same honesty rule as `napl docs` dirty rendering).

Layer visibility is user-toggleable; toggle state lives in the existing URL-state mechanism (`?p=` codec family), not component state — hooks allowlist is closed and this feature adds no new `useEffect`/`useState` outside it.

## Placement

A "Document" view alongside the existing raw-source view wherever a module's prompt is shown (the /source surface and module pages), selected via a shadcn base-ui tab/segmented control. The raw view remains the default until the rendered view ships complete.

## Staging (what can start before the AST parser exists)

The AST parser (#14 Part 1) is prompt-only work queued post-shell-wave; `parseDocument` is not yet in wasm. The view is nevertheless buildable now against **pinned AST fixtures**:

1. Author 3–4 fixture `NaplDocument` JSON files for real repo prompts by hand-applying the pinned astVersion-1 grammar, plus their real attribution/mapl inputs from `.napl/` state. Fixtures live with the site's existing fixture machinery.
2. Build the full view + layers against fixtures; e2e journey specs run against fixture-served pages.
3. When `parseDocument` lands in wasm, a contract step replaces fixture ASTs with live parser output and a one-time comparison test asserts the fixtures matched the parser on those documents (divergence = fixture bug or parser bug; both are findable then). Fixture path is deleted after the swap.

This makes #10 a site-lane feature startable immediately, with the wasm dependency reduced to a final swap.

## Acceptance

- A real module's prompt renders as a typeset document with headings, lists, and fences (fixture-driven until the parser swap).
- Attribution hover, mapl margins, directive chips, and drift treatment all render from compilation inputs and are individually absent when their input is absent.
- e2e journey spec per layer using user-facing locators; no new hooks outside the allowlist; shadcn base-ui for all controls; no new .css.

## Non-goals

- Editing in the rendered view, target-language symbol docs (that is `napl docs`), rendering constructs the astVersion-1 grammar does not recognize, hover in replay mounts (tracked separately with the existing replay-hover question).
