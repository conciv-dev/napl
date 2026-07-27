# Spike TS Target - Checkpoint

Goal: prove NAPL "targets are data" model holds for a 2nd language (TypeScript)
by building a TS surface target package + tsc reference comparison harness.
ALL work in this dir. Repo /Users/omrikatz/Public/web/human-language is READ-ONLY.

## Status: COMPLETE - writing REPORT.md
Final: set-agree 92/92=100%; fn-sig 24/27; shape 16/29; type 4/10; determinism stable x5;
timing ts 5.9ms / tsc 90ms per 26-module corpus. Verdict HOLDS WITH CAVEATS.
results.json + surfaces/ emitted.

## Plan
1. [ ] npm project, pin tree-sitter + tree-sitter-typescript + typescript
2. [ ] surface.scm declarative query + ts-surface extractor -> canonical JSON
3. [ ] tsc-reference extractor (checker exports-of-module) -> canonical JSON
4. [ ] copy ~15 real corpus modules + author hostile fixtures
5. [ ] compare harness: (kind,name) set agreement + signature agreement
6. [ ] constraints table draft
7. [ ] determinism + timing
8. [ ] REPORT.md verdict

## Corpus (real, copied read-only into corpus/real/)
utils, shared, tab-name, use-stable, registry, base64url, tutorial-schema,
ast-types, session, attribution, napl-motion-features(reexport), system-theme,
joins, slug-index, controller-types, tutorial, showcase-search,
container-orientation-store

## Hostile fixtures to author
export * from (REJECT), declaration merging, overloaded fns, namespace export,
export = legacy, dynamic import types

## Key design note
tree-sitter = syntax; tsc = semantic (resolves aliases, infers). Primary metric
= (kind,name) set agreement. Signature agreement is secondary and divergences
directly motivate the constraints table (require explicit annotations etc).

## Pinned versions
tree-sitter 0.21.1, tree-sitter-typescript 0.21.2, typescript 5.6.3, node 22.21.1

## Progress log
- deps installed, native bindings load + Query API works
- 18 real modules copied to corpus/real, 6 hostile + 2 helper modules in corpus/hostile
- surface.scm written + validated captures via qtest.mjs
- KEY parse findings: `default` keyword anonymous (default fn matches both function + default patterns, dedupe in JS); tree-sitter MIS-RECOVERS on indexed-access import type `import('x').Y['k']` (error node); use q.matches() not captures() for name association
- glob `export *` -> tsc expands leaked symbols, tree-sitter cannot see them = core demo of glob constraint
- overloads: emit function_signature records, drop implementation to match tsc call sigs
- NEXT: build canonical.mjs, extract.mjs (ts), reference.mjs (tsc), compare.mjs
