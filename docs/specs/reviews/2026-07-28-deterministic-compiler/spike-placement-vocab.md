# Paper spike: declarative placement vocabulary across rust/ts/python

Question: can placement rules be data (a small vocabulary) rather than
per-target code? Test: express the real layout of three ecosystems plus the
known-gnarly cases (Go, Java) without inventing per-language escape hatches.

## The candidate vocabulary (7 primitives)

1. unit(module) -> file set: how one napl module maps to output files.
   Values: single-file | file-per-decl | dir.
2. container: the packaging unit crates/packages map to.
   Fields: kind (crate|package|module-tree), membership (one|many modules),
   manifest (derived-view template ref | none).
3. path rule: module name + container -> relative path. A template over
   {container_root}/{module_path}/{file}. Case mapping declared
   (snake|kebab|camel) since ecosystems disagree.
4. manifest derivation: which derived views exist (Cargo.toml, package.json,
   __init__.py, mod declarations) and the deterministic template each is
   rendered from over the merged member set. Always derived views per the
   shared-aggregate rule, never owned files.
5. entry linkage: how a container exposes members (lib.rs mod list, index.ts
   re-export barrel, __init__ imports). A derived view like 4.
6. dep expression: how an in-store dependency becomes a target-language
   import/use statement prefix for the compile context (path dep, workspace
   member, relative import, package name).
7. reserved paths: files the toolchain owns that modules may never write
   (target/, node_modules/, __pycache__/, the manifests themselves).

## Fit test

- rust one-crate (our ruling): container{crate, many, Cargo.toml template};
  unit single-file; path {src}/{module_snake}.rs; entry lib.rs mod list;
  dep = use through crate paths. FITS.
- rust module-per-crate (legacy): container{crate, one, Cargo.toml}; path
  {module}/src/lib.rs; workspace members = manifest derivation at the
  workspace container level (containers nest one level: workspace>crate).
  Requires: containers may nest once. FITS with that addition.
- ts package: container{package, many, package.json}; unit single-file;
  path src/{module_kebab}.ts; entry index.ts barrel (derived, named
  re-exports only per surface grammar); dep = relative import or package
  specifier. FITS.
- python: container{module-tree, many, none}; __init__.py = entry linkage
  derived view; path {pkg}/{module_snake}.py. FITS. Note __init__ doubles as
  manifest+entry: fine, both are derived views.
- go (stress): package = directory, one package per dir, import path =
  module path + dir. container{package, many, go.mod at workspace level};
  path {module_snake}/{file}.go BUT go requires package declaration inside
  each file matching dir name: that is a per-file header requirement =
  new primitive? No: it is part of the generated file's required content,
  which the surface grammar/scope gate already owns (a constraint on
  generated content, not placement). FITS with that classification.
- java (stress): dir-per-package with reversed-domain paths, one public
  class per file named after the class. The class-name/file-name coupling
  binds placement to CONTENT (the public class name), which primitives 1-7
  cannot express: placement would depend on the generated code, inverting
  the model (placement is compile-time context, generation follows).
  Resolution candidates: (a) unit=file-per-decl + a naming contract in the
  surface grammar (declared public class name = module-declared name, so
  placement knows it pre-generation); (b) exclude java-style targets from
  v1 vocabulary and note the extension. Prefer (a): it matches the recorded
  surface philosophy (the contract pins the name).

## Verdict

Vocabulary of 7 primitives + one-level container nesting + the
content-coupling caveat handled through the surface grammar covers
rust/ts/python cleanly and go with correct classification; java needs the
declared-name contract (a). No per-language escape hatches surfaced. GOOD
ENOUGH TO PIN at spec level; field-level schema in S1 alongside the other
canonical schemas.
