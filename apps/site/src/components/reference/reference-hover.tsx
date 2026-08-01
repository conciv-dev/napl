import {createContext, useContext, useRef, useState, type ReactElement, type ReactNode} from 'react'
import {useQuery, useQueryClient} from '@tanstack/react-query'
import {Popup, PopupContent, PopupTrigger} from 'fumadocs-twoslash/ui'
import {DynamicCodeBlock} from 'fumadocs-ui/components/dynamic-codeblock'
import {sectionSourcesQueryOptions, githubUrlFor, type ReferenceSource} from '@/lib/reference-sources'
import {cn} from '@/lib/utils'

const ReferenceHoverContext = createContext<string | null>(null)

export interface ReferenceHoverProps {
  sectionId: string
  children?: ReactNode
}

export function ReferenceHover({sectionId, children}: ReferenceHoverProps): ReactElement {
  return <ReferenceHoverContext.Provider value={sectionId}>{children}</ReferenceHoverContext.Provider>
}

const OPEN_DELAY_MS = 450

const LANG_BY_EXTENSION: Record<string, string> = {
  rs: 'rust',
  ts: 'typescript',
  tsx: 'typescript',
  js: 'javascript',
  jsx: 'javascript',
  toml: 'toml',
  json: 'json',
}

const shikiLangForPath = (path: string): string => {
  const extension = path.split('.').at(-1) ?? ''
  return LANG_BY_EXTENSION[extension] ?? 'text'
}

const sourceTitle = (source: ReferenceSource): string =>
  `${source.path}${source.lines ? `:${source.lines[0]}-${source.lines[1]}` : ''}`

function SourceEntry({source}: {source: ReferenceSource}): ReactElement {
  return (
    <div className="border-b border-[var(--fd-border)] py-2 last:border-b-0 last:pb-0">
      <div className="mb-1 flex items-center gap-2 px-1">
        <span className="text-xs font-medium text-[var(--fd-muted-foreground)]">{sourceTitle(source)}</span>
        {source.truncated ? (
          <span
            className="text-[10px] text-[var(--fd-muted-foreground)]"
            title="This file is claimed as a whole; only its opening lines are previewed here"
          >
            truncated
          </span>
        ) : null}
      </div>
      {source.code !== null ? (
        <DynamicCodeBlock lang={shikiLangForPath(source.path)} code={source.code} />
      ) : (
        <p className="px-1 text-sm text-[var(--fd-muted-foreground)]">No preview available.</p>
      )}
      <a
        href={githubUrlFor(source.path, source.lines)}
        target="_blank"
        rel="noreferrer"
        className="block px-1 py-2 text-sm text-[var(--fd-primary)] underline underline-offset-2"
      >
        Open {source.path} on GitHub
      </a>
    </div>
  )
}

function SourceList({sectionId, active}: {sectionId: string; active: boolean}): ReactElement {
  const {data, isPending} = useQuery({...sectionSourcesQueryOptions(sectionId), enabled: active})
  if (!active || isPending) {
    return <div className="animate-pulse px-1 py-2 text-sm text-[var(--fd-muted-foreground)]">Loading source…</div>
  }
  if (!data || data.length === 0) {
    return <p className="px-1 py-2 text-sm text-[var(--fd-muted-foreground)]">No source recorded for this section.</p>
  }
  return (
    <>
      {data.map((source) => (
        <SourceEntry key={`${source.path}:${source.lines?.join('-') ?? 'whole'}`} source={source} />
      ))}
    </>
  )
}

export interface HoverBlockProps {
  children?: ReactNode
}

export function HoverBlock({children}: HoverBlockProps): ReactElement {
  const sectionId = useContext(ReferenceHoverContext)
  const queryClient = useQueryClient()
  const [active, setActive] = useState(false)
  const [tinted, setTinted] = useState(false)
  const tintTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)

  if (!sectionId) return <>{children}</>

  const handleEnter = (): void => {
    setActive(true)
    void queryClient.prefetchQuery(sectionSourcesQueryOptions(sectionId))
    if (tintTimer.current) clearTimeout(tintTimer.current)
    tintTimer.current = setTimeout(() => setTinted(true), OPEN_DELAY_MS)
  }
  const handleLeave = (): void => {
    if (tintTimer.current) clearTimeout(tintTimer.current)
    setTinted(false)
  }

  return (
    <div
      onPointerEnter={handleEnter}
      onPointerLeave={handleLeave}
      className={cn('rounded-md transition-colors motion-reduce:transition-none', tinted && 'bg-[var(--fd-accent)]/40')}
    >
      <Popup delay={OPEN_DELAY_MS}>
        <PopupTrigger
          nativeButton={false}
          render={(triggerProps) => (
            <div {...triggerProps} role="button" tabIndex={0} className="block w-full cursor-help text-left">
              {children}
            </div>
          )}
        />
        <PopupContent
          side="right"
          align="start"
          sideOffset={12}
          className="w-[min(32rem,calc(100vw-2rem))] max-h-96 overflow-x-hidden overflow-y-auto"
        >
          <p className="mb-1 px-1 text-xs font-medium uppercase tracking-wide text-[var(--fd-muted-foreground)]">
            Source
          </p>
          <SourceList sectionId={sectionId} active={active} />
        </PopupContent>
      </Popup>
    </div>
  )
}
