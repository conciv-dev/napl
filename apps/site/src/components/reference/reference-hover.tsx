import {createContext, useContext, useMemo, type ReactElement, type ReactNode} from 'react'
import {useQuery, useQueryClient} from '@tanstack/react-query'
import {Popover} from '@base-ui/react/popover'
import {DynamicCodeBlock} from 'fumadocs-ui/components/dynamic-codeblock'
import {sectionSourcesQueryOptions, githubUrlFor, type ReferenceSource} from '@/lib/reference-sources'

const ReferenceHoverContext = createContext<string | null>(null)

export interface ReferenceHoverProps {
  sectionId: string
  children?: ReactNode
}

export function ReferenceHover({sectionId, children}: ReferenceHoverProps): ReactElement {
  return <ReferenceHoverContext.Provider value={sectionId}>{children}</ReferenceHoverContext.Provider>
}

const OPEN_DELAY_MS = 450
const CLOSE_DELAY_MS = 200
const CURSOR_ANCHOR_HEIGHT = 22
const CURSOR_ANCHOR_OFFSET = 10

interface CursorAnchor {
  element: {getBoundingClientRect: () => DOMRect}
  captureCursor: (clientX: number, clientY: number) => void
  captureBlockStart: (rect: DOMRect) => void
}

const createCursorAnchor = (): CursorAnchor => {
  const point = {x: 0, y: 0, height: CURSOR_ANCHOR_HEIGHT}
  return {
    element: {getBoundingClientRect: () => new DOMRect(point.x, point.y, 1, point.height)},
    captureCursor(clientX, clientY) {
      point.x = clientX
      point.y = clientY - CURSOR_ANCHOR_HEIGHT / 2
      point.height = CURSOR_ANCHOR_HEIGHT
    },
    captureBlockStart(rect) {
      point.x = rect.left
      point.y = rect.top
      point.height = rect.height
    },
  }
}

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

function SourceBadges({source}: {source: ReferenceSource}): ReactElement {
  return (
    <>
      {source.truncated ? (
        <span
          className="text-[10px] text-[var(--fd-muted-foreground)]"
          title="This file is claimed as a whole; only its opening lines are previewed here"
        >
          truncated at {source.truncatedAtLine ?? '?'} lines
        </span>
      ) : null}
      {source.stale ? (
        <span
          className="rounded-full bg-[var(--fd-warning,theme(colors.amber.500))]/20 px-1.5 py-0.5 text-[10px] font-medium text-[var(--fd-warning,theme(colors.amber.700))]"
          title="This attribution entry is not marked fresh against its source"
        >
          stale
        </span>
      ) : null}
    </>
  )
}

function SourceEntry({source}: {source: ReferenceSource}): ReactElement {
  return (
    <div className="border-b border-[var(--fd-border)] py-2 last:border-b-0 last:pb-0">
      <div className="mb-1 flex items-center gap-2 px-1">
        <span className="text-xs font-medium text-[var(--fd-muted-foreground)]">{sourceTitle(source)}</span>
        <SourceBadges source={source} />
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

function SourceList({sectionId}: {sectionId: string}): ReactElement {
  const {data, isPending} = useQuery(sectionSourcesQueryOptions(sectionId))
  if (isPending) {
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
  const anchor = useMemo(createCursorAnchor, [])

  if (!sectionId) return <>{children}</>

  const prefetch = (): void => {
    void queryClient.prefetchQuery(sectionSourcesQueryOptions(sectionId))
  }

  return (
    <Popover.Root>
      <Popover.Trigger
        nativeButton={false}
        openOnHover
        delay={OPEN_DELAY_MS}
        closeDelay={CLOSE_DELAY_MS}
        render={(triggerProps) => (
          <div
            {...triggerProps}
            role="button"
            tabIndex={0}
            onPointerEnter={(event) => {
              anchor.captureCursor(event.clientX, event.clientY)
              prefetch()
              triggerProps.onPointerEnter?.(event)
            }}
            onPointerMove={(event) => {
              if (!event.currentTarget.hasAttribute('data-popup-open')) {
                anchor.captureCursor(event.clientX, event.clientY)
              }
              triggerProps.onPointerMove?.(event)
            }}
            onFocus={(event) => {
              if (event.currentTarget.matches(':focus-visible')) {
                anchor.captureBlockStart(event.currentTarget.getBoundingClientRect())
              }
              prefetch()
              triggerProps.onFocus?.(event)
            }}
            className="block w-full rounded-md text-left transition-colors data-[popup-open]:bg-[var(--fd-accent)]/40 motion-reduce:transition-none"
          >
            {children}
          </div>
        )}
      />
      <Popover.Portal>
        <Popover.Positioner
          anchor={anchor.element}
          side="bottom"
          align="start"
          sideOffset={CURSOR_ANCHOR_OFFSET}
          collisionPadding={16}
        >
          <Popover.Popup
            initialFocus={false}
            finalFocus={false}
            className="z-50 w-[min(28rem,calc(100vw-2rem))] origin-[var(--transform-origin)] overflow-auto rounded-xl border border-fd-border bg-fd-popover p-3 text-sm text-fd-popover-foreground shadow-md focus-visible:outline-none max-h-[min(400px,var(--available-height,400px))] data-[open]:animate-fd-popover-in data-[closed]:animate-fd-popover-out [&_.fd-scroll-container]:max-h-none [&_.fd-scroll-container]:overflow-y-visible"
          >
            <Popover.Title className="mb-1 px-1 text-xs font-medium uppercase tracking-wide text-[var(--fd-muted-foreground)]">
              Source
            </Popover.Title>
            <SourceList sectionId={sectionId} />
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  )
}
