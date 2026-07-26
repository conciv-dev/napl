import type {ReactElement} from 'react'
import type {DirectiveBlock} from '@/lib/rendered-doc/ast-types'
import {StaticEditor} from '@/components/playground/static-editor'

const SURFACE =
  'dark my-4 overflow-hidden rounded-lg border border-[var(--napl-border)] [--napl-bg:#0d1117] [--napl-border:#2b313a] [--napl-chrome:#161b22] [--napl-code:ui-monospace,_SFMono-Regular,_Menlo,_Consolas,_monospace] [--napl-gutter-text:#6e7681] [--napl-muted:#8b949e] [--napl-text:#e6edf3]'

export function DirectiveChip({block, on}: {block: DirectiveBlock; on: boolean}): ReactElement {
  if (!on) {
    return (
      <div
        data-line-start={block.line_start}
        data-line-end={block.line_end}
        data-napl-surface
        role="region"
        aria-label="directive source"
        className={SURFACE}
      >
        <StaticEditor content={`::: ${block.name}\n${block.text}\n:::`} />
      </div>
    )
  }
  return (
    <div
      data-line-start={block.line_start}
      data-line-end={block.line_end}
      data-napl-surface
      role="region"
      aria-label={`directive, ${block.name}`}
      className={SURFACE}
    >
      <div className="flex items-center gap-2 border-b border-[var(--napl-border)] bg-[var(--napl-chrome)] px-3 py-1.5">
        <span className="rounded-md bg-fd-primary/10 px-2 py-0.5 font-mono text-xs font-medium text-fd-primary">
          {block.name}
        </span>
        <span className="text-xs text-[var(--napl-muted)]">directive</span>
      </div>
      <StaticEditor content={block.text} />
    </div>
  )
}
