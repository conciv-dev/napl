import {createContext, useContext, type ReactElement, type ReactNode} from 'react'
import {useQuery, useQueryClient} from '@tanstack/react-query'
import {Popup, PopupContent, PopupTrigger} from 'fumadocs-twoslash/ui'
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

  if (!sectionId) return <>{children}</>

  return (
    <Popup delay={OPEN_DELAY_MS}>
      <PopupTrigger
        nativeButton={false}
        render={(triggerProps) => (
          <div
            {...triggerProps}
            role="button"
            tabIndex={0}
            onPointerEnter={(event) => {
              void queryClient.prefetchQuery(sectionSourcesQueryOptions(sectionId))
              triggerProps.onPointerEnter?.(event)
            }}
            onFocus={(event) => {
              void queryClient.prefetchQuery(sectionSourcesQueryOptions(sectionId))
              triggerProps.onFocus?.(event)
            }}
            className="block w-full cursor-help rounded-md text-left transition-colors data-[popup-open]:bg-[var(--fd-accent)]/40 motion-reduce:transition-none"
          >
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
        <SourceList sectionId={sectionId} />
      </PopupContent>
    </Popup>
  )
}
