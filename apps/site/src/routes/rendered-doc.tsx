import {createFileRoute} from '@tanstack/react-router'
import {HomeLayout} from 'fumadocs-ui/layouts/home'
import {baseOptions} from '@/lib/layout.shared'
import {
  defaultRenderedDocSlug,
  isRenderedDocSlug,
  loadRenderedDoc,
  loadRenderedDocListings,
} from '@/lib/rendered-doc/fixtures'
import {decodeLayers, encodeLayers} from '@/lib/state-codecs/layers-codec'
import type {LayerVisibility} from '@/lib/rendered-doc/layer-inputs'
import {RenderedDocView} from '@/components/rendered-doc/rendered-doc-view'
import {ToggleGroup, ToggleGroupItem} from '@/components/ui/toggle-group'

interface RenderedDocSearch {
  doc?: string
  layers?: string
}

export const Route = createFileRoute('/rendered-doc')({
  validateSearch: (search: Record<string, unknown>): RenderedDocSearch => ({
    doc: typeof search.doc === 'string' ? search.doc : undefined,
    layers: typeof search.layers === 'string' ? search.layers : undefined,
  }),
  loaderDeps: ({search}) => ({doc: search.doc}),
  loader: async ({deps}) => {
    const listings = await loadRenderedDocListings()
    const slug = isRenderedDocSlug(deps.doc) ? deps.doc : defaultRenderedDocSlug
    const fixture = await loadRenderedDoc(slug)
    return {listings, fixture, slug}
  },
  component: RenderedDoc,
})

function RenderedDoc() {
  const {listings, fixture, slug} = Route.useLoaderData()
  const {layers} = Route.useSearch()
  const navigate = Route.useNavigate()
  const visibility = decodeLayers(layers)

  const onSelectDoc = (next: string) => {
    void navigate({
      search: (prev) => ({...prev, doc: next}),
      replace: true,
      resetScroll: false,
    })
  }

  const onVisibilityChange = (next: LayerVisibility) => {
    const encoded = encodeLayers(next)
    void navigate({
      search: (prev) => ({...prev, layers: encoded === '' ? undefined : encoded}),
      replace: true,
      resetScroll: false,
    })
  }

  const {meta} = fixture

  return (
    <HomeLayout {...baseOptions()}>
      <main className="mx-auto flex w-full max-w-5xl flex-col gap-5 px-4 py-6 lg:px-6">
        <header className="flex flex-col gap-3">
          <div className="flex flex-col gap-1">
            <h1 className="font-mono text-2xl font-semibold tracking-tight">{meta.module}</h1>
            <p className="text-sm text-fd-muted-foreground">
              {meta.promptPath} · gen {meta.gen} · AST v{meta.astVersion}
            </p>
          </div>
          {listings.length > 1 ? (
            <ToggleGroup
              aria-label="Choose a document"
              value={[slug]}
              onValueChange={(next) => {
                const chosen = next[0]
                if (chosen && chosen !== slug) onSelectDoc(chosen)
              }}
              spacing={1}
              className="w-fit flex-wrap rounded-lg border border-fd-border bg-fd-card p-0.5"
            >
              {listings.map((listing) => (
                <ToggleGroupItem
                  key={listing.slug}
                  value={listing.slug}
                  size="sm"
                  className="h-auto rounded-md px-2.5 py-1 font-mono text-xs font-normal text-fd-muted-foreground aria-pressed:bg-fd-primary/10 aria-pressed:font-medium aria-pressed:text-fd-primary"
                >
                  {listing.meta.module}
                </ToggleGroupItem>
              ))}
            </ToggleGroup>
          ) : null}
        </header>
        <RenderedDocView fixture={fixture} visibility={visibility} onVisibilityChange={onVisibilityChange} />
      </main>
    </HomeLayout>
  )
}
