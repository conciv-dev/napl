import '@napl-lang/editor/styles.css'
import {useId, type ReactElement} from 'react'
import {displayTabName} from './tab-name'
import {Button} from '@/components/ui/button'
import {Slider} from '@/components/ui/slider'
import {
  GEN_BUTTON,
  GHOST_BUTTON,
  PANE,
  PANE_DIVIDER,
  PANES,
  SCRUB,
  STATIC_CONTENT,
  STATIC_EDITOR,
  STATIC_GUTTER,
  STATIC_GUTTER_LINE,
  STATIC_LINE,
  STATIC_SCROLLER,
  STATUS,
  TAB,
  TAB_DOT,
  TAB_INDICATOR,
  TAB_NAME,
  TAB_STRIP,
  TOOLBAR,
} from './playground-classes'

export interface HeroGeneratedFile {
  name: string
  content: string
}

export interface HeroFallbackData {
  module: string
  promptFile: string
  promptContent: string
  generated: HeroGeneratedFile[]
  maplFile: string | null
}

type StaticTab = {name: string; language: 'napl' | 'source' | 'mapl'}

function StaticEditor({content}: {content: string}): ReactElement {
  const lines = content.split('\n')
  return (
    <div className={STATIC_EDITOR} aria-hidden="true">
      <div className={STATIC_SCROLLER}>
        <div className={STATIC_GUTTER}>
          {lines.map((line, index) => (
            <div key={index} className={STATIC_GUTTER_LINE}>
              {index + 1}
            </div>
          ))}
        </div>
        <div className={STATIC_CONTENT} data-static-content="">
          {lines.map((line, index) => (
            <div key={index} className={STATIC_LINE}>
              {line === '' ? '​' : line}
            </div>
          ))}
        </div>
      </div>
    </div>
  )
}

function StaticTabs({tabs, label, controls}: {tabs: StaticTab[]; label: string; controls: string}): ReactElement {
  return (
    <div className={TAB_STRIP} role="tablist" aria-label={label}>
      {tabs.map((tab, index) => (
        <button
          type="button"
          key={tab.name}
          role="tab"
          aria-selected={index === 0}
          aria-controls={controls}
          tabIndex={index === 0 ? 0 : -1}
          title={tab.name}
          data-language={tab.language}
          data-file={tab.name}
          className={TAB}
        >
          <span className={TAB_DOT} data-language={tab.language} aria-hidden="true" />
          <span className={TAB_NAME}>{displayTabName(tab.name)}</span>
          {index === 0 ? <span data-tab-indicator="" className={TAB_INDICATOR} /> : null}
        </button>
      ))}
    </div>
  )
}

export function PlaygroundStatic({data}: {data: HeroFallbackData}): ReactElement {
  const langEditorId = useId()
  const genEditorId = useId()
  const langTabs: StaticTab[] = [
    {name: data.promptFile, language: 'napl'},
    ...(data.maplFile ? [{name: data.maplFile, language: 'mapl'} satisfies StaticTab] : []),
  ]
  const genTabs: StaticTab[] = data.generated.map((file): StaticTab => ({name: file.name, language: 'source'}))
  const genContent = data.generated[0]?.content ?? ''

  return (
    <div className="napl-playground" data-hero-fallback={data.module} role="region" aria-label="Interactive example">
      <div className={TOOLBAR}>
        <Button type="button" className={GEN_BUTTON} disabled>
          Generate
        </Button>
        <Button type="button" className={GHOST_BUTTON} disabled>
          Reset
        </Button>
        <Slider className={SCRUB} min={0} max={1} value={[0]} disabled aria-label="Replay position" />
        <span className={STATUS}>loading wasm…</span>
      </div>
      <div className="napl-playground dark">
        <div className="napl-playground__chrome">
          <div className="napl-playground__dots" aria-hidden="true">
            <span />
            <span />
            <span />
          </div>
          <span className="napl-playground__title">{data.module}.napl</span>
        </div>
        {genTabs.length > 0 ? (
          <div className={PANES}>
            <div className={PANE} data-pane="language">
              <StaticTabs tabs={langTabs} label="Prompt and machine layer" controls={langEditorId} />
              <div id={langEditorId} className="napl-playground__editor" role="region" aria-label="Prompt">
                <StaticEditor content={data.promptContent} />
              </div>
            </div>
            <div className={`${PANE} ${PANE_DIVIDER}`} data-pane="generated">
              <StaticTabs tabs={genTabs} label="Generated code" controls={genEditorId} />
              <div id={genEditorId} className="napl-playground__editor" role="region" aria-label="Generated source">
                <StaticEditor content={genContent} />
              </div>
            </div>
          </div>
        ) : (
          <div className={PANE} data-pane="language">
            <StaticTabs tabs={langTabs} label="Prompt and machine layer" controls={langEditorId} />
            <div id={langEditorId} className="napl-playground__editor" role="region" aria-label="Prompt">
              <StaticEditor content={data.promptContent} />
            </div>
          </div>
        )}
        <div className="napl-playground__margin" data-testid="napl-playground-output">
          <div className="napl-playground__placeholder">
            Press Generate to watch the agent build this module from the prompt.
          </div>
        </div>
      </div>
    </div>
  )
}
