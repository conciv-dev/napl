import {createFileRoute, Link, useRouter} from '@tanstack/react-router'
import {useCallback} from 'react'
import {HomeLayout} from 'fumadocs-ui/layouts/home'
import {baseOptions} from '@/lib/layout.shared'
import {showcaseIndex} from '@/lib/fixtures'
import {getPrefs, updatePrefs} from '@/server/session'
import {resolveShowcaseModule, showcaseSearchFor, validateShowcaseSearch} from '@/lib/showcase-search'
import type {ShowcaseView} from '@/lib/showcase-search'
import {renderedDocSlugByModule} from '@/lib/rendered-doc/slug-index'
import {decodeLayers, encodeLayers} from '@/lib/state-codecs/layers-codec'
import type {LayerVisibility} from '@/lib/rendered-doc/layer-inputs'
import {ShowcaseBrowser} from '@/components/showcase/showcase-browser'

const moduleIds = showcaseIndex.map((entry) => entry.module)

export const Route = createFileRoute('/source')({
  validateSearch: validateShowcaseSearch,
  loader: async () => {
    const prefs = await getPrefs()
    return {hintDismissed: prefs.hintDismissed}
  },
  component: Source,
})

function Source() {
  const {hintDismissed} = Route.useLoaderData()
  const {module, view, layers} = Route.useSearch()
  const navigate = Route.useNavigate()
  const router = useRouter()
  const selected = resolveShowcaseModule(module, moduleIds)
  const docSlug = renderedDocSlugByModule[selected] ?? null
  const docView = view === 'doc' && docSlug !== null
  const visibility = decodeLayers(layers)

  const onSelect = useCallback(
    (next: string) => {
      void navigate({search: showcaseSearchFor(next, moduleIds), replace: true, resetScroll: false})
    },
    [navigate],
  )

  const onViewChange = useCallback(
    (next: ShowcaseView) => {
      void navigate({
        search: (prev) => ({
          ...prev,
          view: next === 'doc' ? 'doc' : undefined,
          layers: next === 'doc' ? prev.layers : undefined,
        }),
        replace: true,
        resetScroll: false,
      })
    },
    [navigate],
  )

  const onVisibilityChange = useCallback(
    (next: LayerVisibility) => {
      const encoded = encodeLayers(next)
      void navigate({
        search: (prev) => ({...prev, layers: encoded === '' ? undefined : encoded}),
        replace: true,
        resetScroll: false,
      })
    },
    [navigate],
  )

  const onDismissHint = useCallback(() => {
    void updatePrefs({data: {hintDismissed: true}}).then(() => router.invalidate())
  }, [router])

  return (
    <HomeLayout {...baseOptions()}>
      <main className="flex w-full flex-col gap-3 px-4 py-4 lg:px-6">
        <header className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
          <h1 className="text-xl font-semibold tracking-tight">napl toolchain source</h1>
          <p className="text-sm text-fd-muted-foreground">
            Every module of the napl toolchain, as written: the .napl prompt, the machine notes, and the Rust the
            generator produced from it.
          </p>
          <Link
            to="/docs/$"
            params={{_splat: 'writing-prompts'}}
            className="text-sm font-medium text-fd-primary underline-offset-4 hover:underline"
          >
            How these prompts are written →
          </Link>
        </header>
        <ShowcaseBrowser
          selected={selected}
          onSelect={onSelect}
          hintDismissed={hintDismissed}
          onDismissHint={onDismissHint}
          docSlug={docSlug}
          docView={docView}
          onViewChange={onViewChange}
          visibility={visibility}
          onVisibilityChange={onVisibilityChange}
        />
      </main>
    </HomeLayout>
  )
}
