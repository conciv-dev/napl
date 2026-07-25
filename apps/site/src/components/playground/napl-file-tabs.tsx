import {useEffect, useId, useRef, type KeyboardEvent, type ReactElement} from 'react'
import {m} from 'motion/react'
import {TAB, TAB_DOT, TAB_INDICATOR, TAB_NAME, TAB_STRIP} from './playground-classes'

export type NaplTabKind = 'napl' | 'source' | 'mapl'

export interface NaplTab {
  name: string
  language: NaplTabKind
}

export interface NaplFileTabsProps {
  files: NaplTab[]
  activeFile: string
  label: string
  controls: string
  onSelect: (name: string) => void
}

const PROMPT_ALIAS = '\u{1F9D1}'
const REPLY_ALIAS = '\u{1F916}'

export function displayTabName(name: string): string {
  if (name.endsWith('.napl')) return `${name.slice(0, -5)}.${PROMPT_ALIAS}`
  if (name.endsWith('.mapl')) return `${name.slice(0, -5)}.${REPLY_ALIAS}`
  return name
}

const INDICATOR_SPRING = {type: 'spring', stiffness: 400, damping: 34} as const

export function NaplFileTabs({files, activeFile, label, controls, onSelect}: NaplFileTabsProps): ReactElement {
  const indicatorId = useId()
  const stripRef = useRef<HTMLDivElement | null>(null)
  const firstRun = useRef(true)
  const active = files.some((file) => file.name === activeFile) ? activeFile : files[0]?.name

  useEffect(() => {
    if (firstRun.current) {
      firstRun.current = false
      return
    }
    const strip = stripRef.current
    if (!strip) return
    const selected = strip.querySelector('[aria-selected="true"]')
    if (!(selected instanceof HTMLElement)) return
    const reduced = typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches
    selected.scrollIntoView({inline: 'nearest', block: 'nearest', behavior: reduced ? 'auto' : 'smooth'})
  }, [active])

  const focusTab = (name: string): void => {
    const strip = stripRef.current
    const button = strip?.querySelector(`[data-file="${name}"]`)
    if (button instanceof HTMLElement) button.focus()
  }

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>): void => {
    const {key} = event
    if (key !== 'ArrowLeft' && key !== 'ArrowRight' && key !== 'Home' && key !== 'End') return
    const current = files.findIndex((file) => file.name === active)
    if (current < 0) return
    const last = files.length - 1
    let next = current
    if (key === 'ArrowLeft') next = current === 0 ? last : current - 1
    else if (key === 'ArrowRight') next = current === last ? 0 : current + 1
    else if (key === 'Home') next = 0
    else next = last
    const target = files[next]
    if (!target || target.name === active) return
    event.preventDefault()
    onSelect(target.name)
    focusTab(target.name)
  }

  return (
    <div className={TAB_STRIP} role="tablist" aria-label={label} ref={stripRef} onKeyDown={onKeyDown}>
      {files.map((file) => {
        const selected = file.name === active
        return (
          <button
            type="button"
            key={file.name}
            role="tab"
            aria-selected={selected}
            aria-controls={controls}
            tabIndex={selected ? 0 : -1}
            title={file.name}
            data-language={file.language}
            data-file={file.name}
            className={TAB}
            onClick={() => onSelect(file.name)}
          >
            <span className={TAB_DOT} data-language={file.language} aria-hidden="true" />
            <span className={TAB_NAME}>{displayTabName(file.name)}</span>
            {selected ? (
              <m.span
                layoutId={indicatorId}
                data-tab-indicator=""
                className={TAB_INDICATOR}
                transition={INDICATOR_SPRING}
              />
            ) : null}
          </button>
        )
      })}
    </div>
  )
}
