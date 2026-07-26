import {lazy, Suspense, type ReactElement} from 'react'
import {Group, Panel, Separator} from 'react-resizable-panels'
import {useResolvedTheme} from '@/components/theme/theme-context'
import {showcaseIndex} from '@/lib/fixtures'
import type {ShowcaseView} from '@/lib/showcase-search'
import type {LayerVisibility} from '@/lib/rendered-doc/layer-inputs'
import {ModuleTree} from './module-tree'

const ShowcaseDetail = lazy(() =>
  import('./showcase-detail-impl').then((module) => ({default: module.ShowcaseDetailClient})),
)

export interface ShowcaseBrowserProps {
  selected: string
  onSelect: (module: string) => void
  hintDismissed: boolean
  onDismissHint: () => void
  docSlug: string | null
  docView: boolean
  onViewChange: (view: ShowcaseView) => void
  visibility: LayerVisibility
  onVisibilityChange: (next: LayerVisibility) => void
}

const DetailFallback = (): ReactElement => (
  <div className="flex h-full items-center justify-center text-sm text-fd-muted-foreground">Loading workbench…</div>
)

export function ShowcaseBrowser({
  selected,
  onSelect,
  hintDismissed,
  onDismissHint,
  docSlug,
  docView,
  onViewChange,
  visibility,
  onVisibilityChange,
}: ShowcaseBrowserProps): ReactElement {
  const resolvedTheme = useResolvedTheme()
  const theme = resolvedTheme === 'light' ? 'light' : 'dark'

  return (
    <div className="h-[calc(100dvh-9.5rem)] min-h-[540px] w-full overflow-hidden rounded-xl border border-fd-border bg-fd-card shadow-sm">
      <Group orientation="horizontal" className="h-full">
        <Panel defaultSize="20%" minSize="14%" maxSize="34%" className="min-w-0">
          <div data-testid="sidebar" className="flex h-full flex-col bg-fd-secondary/40">
            <div className="shrink-0 border-b border-fd-border px-3 py-2.5 text-[11px] font-semibold uppercase tracking-wider text-fd-muted-foreground max-sm:px-1 max-sm:text-center">
              <span className="max-sm:sr-only">Modules · </span>
              <span className="tabular-nums">{showcaseIndex.length}</span>
            </div>
            <div className="min-h-0 flex-1 overflow-auto p-2 max-sm:p-1">
              <ModuleTree entries={showcaseIndex} selected={selected} onSelect={onSelect} />
            </div>
          </div>
        </Panel>
        <Separator
          aria-label="Resize the sidebar"
          className="w-1.5 shrink-0 cursor-col-resize bg-fd-border/70 outline-none transition-colors hover:bg-fd-primary data-[separator=active]:bg-fd-primary data-[separator=hover]:bg-fd-primary"
        />
        <Panel defaultSize="80%" minSize="40%" className="min-w-0">
          <Suspense fallback={<DetailFallback />}>
            <ShowcaseDetail
              key={selected}
              name={selected}
              theme={theme}
              hintDismissed={hintDismissed}
              onDismissHint={onDismissHint}
              docSlug={docSlug}
              docView={docView}
              onViewChange={onViewChange}
              visibility={visibility}
              onVisibilityChange={onVisibilityChange}
            />
          </Suspense>
        </Panel>
      </Group>
    </div>
  )
}
