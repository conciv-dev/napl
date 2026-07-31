# AGENTS.md (apps/site)

Package-local notes. The root AGENTS.md's rules apply here too; this file
only adds what is specific to the site.

## Reference fixture regeneration

`src/fixtures/reference.json` is generated, not authored. Regenerate it
with:

```
node --experimental-strip-types apps/site/scripts/generate-reference.ts
```

Run from the repo root with `NAPL_BIN` pointing at a built `napl` binary
(or `napl` on `PATH`). The staleness gate (`test/validators/*-staleness*`)
runs the same generator in `--check` mode and fails the build if the
committed fixture no longer matches what the binary would produce; its
failure message prints this exact command.
