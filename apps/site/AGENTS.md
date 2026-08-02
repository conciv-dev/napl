# AGENTS.md (apps/site)

Package-local notes. The root AGENTS.md's rules apply here too; this file
only adds what is specific to the site.

## Why reference-hover uses @base-ui/react directly

`src/components/reference/reference-hover.tsx` composes `Popover` from
`@base-ui/react` instead of `Popup`/`PopupContent` from `fumadocs-twoslash/ui`.
This is the written justification the fumadocs-components law requires.

The reference hover must anchor to the pointer, which means passing a virtual
element to the popover positioner's `anchor` prop. `PopupContent` renders
`Popover.Positioner` internally and forwards its own props to `Popover.Popup`,
so `anchor` cannot reach the positioner through that wrapper. twoslash also
hand-rolls its open and close timers instead of exposing base-ui's native
`openOnHover` / `delay` / `closeDelay` on the trigger, which is what gives us
hover intent (`restMs`) and `safePolygon` hoverable content for free.

The wrapper hides base-ui capabilities the UX requires, so we compose the same
library twoslash composes, one layer down. Nothing is hand-rolled: open intent,
close grace, safe-polygon traversal, flip and shift, and the open and close
animations all come from base-ui and the fumadocs theme tokens. The surface is
styled with Tailwind utilities carrying the same values twoslash's
`.fd-twoslash-popover` rule used, since the tailwind-only-classnames rule bans
that class in site source.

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
