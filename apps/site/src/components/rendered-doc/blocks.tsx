import type {ReactElement} from 'react'
import type {Block, HeadingBlock, ListBlock} from '@/lib/rendered-doc/ast-types'
import type {AttributionSlice, DriftReport, LayerVisibility} from '@/lib/rendered-doc/layer-inputs'
import {driftForRange, toBodyRange} from '@/lib/rendered-doc/joins'
import {StaticEditor} from '@/components/playground/static-editor'
import {Spans} from './spans'
import {Sentences} from './sentence'
import {DirectiveChip} from './directive-chip'

export interface RenderContext {
  attribution: AttributionSlice[] | null
  offset: number
  layers: LayerVisibility
  drift: DriftReport | null
  astVersion: number
}

const HEADING_TAGS = ['h2', 'h2', 'h3', 'h4', 'h5', 'h6', 'h6'] as const

const HEADING_CLASS: Record<number, string> = {
  1: 'mt-8 mb-3 text-2xl font-semibold tracking-tight text-fd-foreground',
  2: 'mt-8 mb-3 text-xl font-semibold tracking-tight text-fd-foreground',
  3: 'mt-6 mb-2 text-lg font-semibold text-fd-foreground',
}

function headingClass(level: number): string {
  return HEADING_CLASS[level] ?? 'mt-5 mb-2 text-base font-semibold text-fd-foreground'
}

function driftInfo(block: Block, ctx: RenderContext): {drifted: boolean; summary: string} {
  if (!ctx.layers.drift || !ctx.drift || !ctx.drift.drifted || ctx.drift.side !== 'prompt') {
    return {drifted: false, summary: ''}
  }
  const ranges = driftForRange(ctx.drift.promptRanges, toBodyRange(block, ctx.offset))
  if (ranges.length === 0) return {drifted: false, summary: ''}
  return {drifted: true, summary: ranges.map((range) => range.summary).join(' ')}
}

function driftClass(drifted: boolean): string {
  return drifted ? ' -ml-3 rounded-sm border-l-2 border-amber-500/60 bg-amber-500/5 pl-3' : ''
}

export function BlockView({block, ctx}: {block: Block; ctx: RenderContext}): ReactElement | null {
  const attributionActive = ctx.layers.attribution && ctx.attribution !== null
  const {drifted, summary} = driftInfo(block, ctx)

  switch (block.kind) {
    case 'heading':
      return <HeadingView block={block} drifted={drifted} summary={summary} />
    case 'paragraph':
      return (
        <p
          data-line-start={block.line_start}
          data-line-end={block.line_end}
          title={drifted ? summary : undefined}
          className={`my-4 leading-7 text-fd-foreground/90${driftClass(drifted)}`}
        >
          <Sentences
            sentences={block.sentences}
            attribution={ctx.attribution}
            offset={ctx.offset}
            active={attributionActive}
          />
        </p>
      )
    case 'list':
      return <ListView block={block} ctx={ctx} active={attributionActive} drifted={drifted} summary={summary} />
    case 'code_fence':
      return (
        <div
          data-line-start={block.line_start}
          data-line-end={block.line_end}
          data-napl-surface
          role="region"
          aria-label={block.info ? `code sample, ${block.info}` : 'code sample'}
          className="dark my-4 overflow-hidden rounded-lg border border-[var(--napl-border)] [--napl-bg:#0d1117] [--napl-border:#2b313a] [--napl-chrome:#161b22] [--napl-code:ui-monospace,_SFMono-Regular,_Menlo,_Consolas,_monospace] [--napl-gutter-text:#6e7681] [--napl-muted:#8b949e] [--napl-text:#e6edf3]"
        >
          {block.info ? (
            <div className="border-b border-[var(--napl-border)] bg-[var(--napl-chrome)] px-3 py-1.5 font-mono text-xs text-[var(--napl-muted)]">
              {block.info}
            </div>
          ) : null}
          <StaticEditor content={block.text} />
        </div>
      )
    case 'thematic_break':
      return <hr data-line-start={block.line_start} data-line-end={block.line_end} className="my-8 border-fd-border" />
    case 'directive':
      return <DirectiveChip block={block} on={ctx.layers.directives && ctx.astVersion >= 2} />
  }
}

function HeadingView({
  block,
  drifted,
  summary,
}: {
  block: HeadingBlock
  drifted: boolean
  summary: string
}): ReactElement {
  const Tag = HEADING_TAGS[block.level] ?? 'h6'
  return (
    <Tag
      data-line-start={block.line_start}
      data-line-end={block.line_end}
      title={drifted ? summary : undefined}
      className={headingClass(block.level) + driftClass(drifted)}
    >
      <Spans spans={block.spans} />
    </Tag>
  )
}

function ListView({
  block,
  ctx,
  active,
  drifted,
  summary,
}: {
  block: ListBlock
  ctx: RenderContext
  active: boolean
  drifted: boolean
  summary: string
}): ReactElement {
  const itemGap = block.tight ? 'my-0.5' : 'my-2'
  const listClass =
    (block.ordered ? 'list-decimal' : 'list-disc') +
    ' my-4 pl-6 text-fd-foreground/90 marker:text-fd-muted-foreground' +
    driftClass(drifted)
  const items = block.items.map((item, index) => (
    <li key={index} data-line-start={item.line_start} data-line-end={item.line_end} className={`${itemGap} leading-7`}>
      <Sentences sentences={item.sentences} attribution={ctx.attribution} offset={ctx.offset} active={active} />
    </li>
  ))
  const commonProps = {
    'data-line-start': block.line_start,
    'data-line-end': block.line_end,
    title: drifted ? summary : undefined,
    className: listClass,
  }
  return block.ordered ? <ol {...commonProps}>{items}</ol> : <ul {...commonProps}>{items}</ul>
}
