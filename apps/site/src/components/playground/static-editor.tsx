import {type ReactElement} from 'react'

const STATIC_EDITOR = 'h-full max-h-[min(72vh,620px)] overflow-hidden bg-[var(--napl-bg)]'

const STATIC_SCROLLER =
  "flex items-start [font-family:var(--napl-code)] text-[13.5px] leading-[1.62] overflow-hidden [font-feature-settings:'calt'_1,'liga'_0]"

const STATIC_GUTTER = 'flex-none py-3 text-[var(--napl-gutter-text)] text-right select-none'

const STATIC_GUTTER_LINE = 'px-2 min-w-[20px]'

const STATIC_CONTENT =
  'flex-auto min-w-0 py-3 text-[var(--napl-text)] whitespace-pre overflow-x-auto ' +
  'supports-[(scrollbar-width:thin)_and_(not_selector(::-webkit-scrollbar))]:[scrollbar-width:thin] ' +
  'supports-[(scrollbar-width:thin)_and_(not_selector(::-webkit-scrollbar))]:[scrollbar-color:var(--napl-border)_transparent] ' +
  '[&::-webkit-scrollbar]:w-[11px] [&::-webkit-scrollbar]:h-[11px] ' +
  '[&::-webkit-scrollbar-track]:bg-transparent ' +
  '[&::-webkit-scrollbar-thumb]:bg-[var(--napl-border)] [&::-webkit-scrollbar-thumb]:bg-clip-content ' +
  '[&::-webkit-scrollbar-thumb]:border-2 [&::-webkit-scrollbar-thumb]:border-transparent [&::-webkit-scrollbar-thumb]:rounded-[7px] ' +
  '[&::-webkit-scrollbar-thumb:hover]:bg-[var(--napl-muted)] ' +
  '[&::-webkit-scrollbar-corner]:bg-transparent'

const STATIC_LINE = 'pr-0.5 pl-1.5'

export function StaticEditor({content}: {content: string}): ReactElement {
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
