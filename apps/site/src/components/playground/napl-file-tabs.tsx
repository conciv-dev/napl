import {useId, type ReactElement} from 'react'
import {Tabs} from '@base-ui/react/tabs'
import {m} from 'motion/react'
import {TAB, TAB_DOT, TAB_INDICATOR, TAB_NAME, TAB_STRIP} from './playground-classes'
import {displayTabName} from './tab-name'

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

const INDICATOR_SPRING = {type: 'spring', stiffness: 400, damping: 34} as const

function scrollTabIntoView(button: HTMLElement | null): void {
  if (!button) return
  const reduced = typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches
  button.scrollIntoView({inline: 'nearest', block: 'nearest', behavior: reduced ? 'auto' : 'smooth'})
}

export function NaplFileTabs({files, activeFile, label, controls, onSelect}: NaplFileTabsProps): ReactElement {
  const indicatorId = useId()
  const active = files.some((file) => file.name === activeFile) ? activeFile : files[0]?.name

  return (
    <Tabs.Root value={active} onValueChange={(value) => onSelect(String(value))}>
      <Tabs.List className={TAB_STRIP} aria-label={label} activateOnFocus>
        {files.map((file) => {
          const selected = file.name === active
          return (
            <Tabs.Tab
              key={file.name}
              value={file.name}
              aria-controls={controls}
              title={file.name}
              data-language={file.language}
              data-file={file.name}
              className={TAB}
              onClick={(event) => scrollTabIntoView(event.currentTarget)}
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
            </Tabs.Tab>
          )
        })}
      </Tabs.List>
    </Tabs.Root>
  )
}
