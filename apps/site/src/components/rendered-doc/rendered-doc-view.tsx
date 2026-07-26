import '@napl-lang/editor/styles.css'
import {Fragment, type ReactElement} from 'react'
import type {Block} from '@/lib/rendered-doc/ast-types'
import type {LayerKey, LayerVisibility, MaplRecord, RenderedDocFixture} from '@/lib/rendered-doc/layer-inputs'
import {bodyLineOffset, toBodyRange} from '@/lib/rendered-doc/joins'
import {BlockView, type RenderContext} from './blocks'
import {MaplMargin} from './mapl-margin'
import {LayerToggles} from './layer-toggles'
import {FrontmatterSummary} from './frontmatter-summary'
import {DriftBanner} from './drift-banner'

function assignMapl(body: Block[], mapl: MaplRecord[] | null, offset: number): MaplRecord[][] {
  const byBlock: MaplRecord[][] = body.map(() => [])
  if (!mapl) return byBlock
  for (const record of mapl) {
    const [start, end] = record.promptLines
    const index = body.findIndex((block) => {
      const [blockStart, blockEnd] = toBodyRange(block, offset)
      return start <= blockEnd && blockStart <= end
    })
    const bucket = index >= 0 ? byBlock[index] : undefined
    if (bucket) bucket.push(record)
  }
  return byBlock
}

function availableLayers(fixture: RenderedDocFixture): LayerKey[] {
  const layers: LayerKey[] = []
  if (fixture.attribution && fixture.attribution.length > 0) layers.push('attribution')
  if (fixture.mapl && fixture.mapl.length > 0) layers.push('mapl')
  if (fixture.document.astVersion >= 2 && fixture.document.body.some((block) => block.kind === 'directive')) {
    layers.push('directives')
  }
  if (fixture.drift && fixture.drift.drifted && fixture.drift.side === 'prompt') layers.push('drift')
  return layers
}

export interface RenderedDocViewProps {
  fixture: RenderedDocFixture
  visibility: LayerVisibility
  onVisibilityChange: (next: LayerVisibility) => void
}

export function RenderedDocView({fixture, visibility, onVisibilityChange}: RenderedDocViewProps): ReactElement {
  const {document, attribution, mapl, drift} = fixture
  const offset = bodyLineOffset(document)
  const available = availableLayers(fixture)
  const maplByBlock = assignMapl(document.body, mapl, offset)
  const maplOn = available.includes('mapl') && visibility.mapl
  const driftOn = available.includes('drift') && visibility.drift
  const showBanner = drift !== null && drift.drifted && (drift.side === 'code' || driftOn)

  const ctx: RenderContext = {
    attribution,
    offset,
    layers: visibility,
    drift,
    astVersion: document.astVersion,
  }

  return (
    <div className="flex flex-col gap-5">
      {available.length > 0 ? (
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-xs font-medium uppercase tracking-wide text-fd-muted-foreground">Layers</span>
          <LayerToggles available={available} visibility={visibility} onChange={onVisibilityChange} />
        </div>
      ) : null}

      {document.frontmatter ? <FrontmatterSummary frontmatter={document.frontmatter} /> : null}

      {drift && showBanner ? <DriftBanner drift={drift} /> : null}

      <div className="mx-auto w-full max-w-4xl">
        <div className="grid grid-cols-1 gap-x-4 md:grid-cols-[minmax(0,1fr)_3rem]">
          {document.body.map((block, index) => (
            <Fragment key={index}>
              <div className="min-w-0">
                <BlockView block={block} ctx={ctx} />
              </div>
              <div className="md:pt-4">{maplOn ? <MaplMargin records={maplByBlock[index] ?? []} /> : null}</div>
            </Fragment>
          ))}
        </div>
      </div>
    </div>
  )
}
