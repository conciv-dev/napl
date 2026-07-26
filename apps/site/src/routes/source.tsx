import {createFileRoute, Link, useRouter} from '@tanstack/react-router'
import {useCallback} from 'react'
import {HomeLayout} from 'fumadocs-ui/layouts/home'
import {baseOptions} from '@/lib/layout.shared'
import {showcaseIndex} from '@/lib/fixtures'
import {getPrefs, updatePrefs} from '@/server/session'
import {resolveShowcaseModule, showcaseSearchFor, validateShowcaseSearch} from '@/lib/showcase-search'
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
  const {module} = Route.useSearch()
  const navigate = Route.useNavigate()
  const router = useRouter()
  const selected = resolveShowcaseModule(module, moduleIds)

  const onSelect = useCallback(
    (next: string) => {
      void navigate({search: showcaseSearchFor(next, moduleIds), replace: true, resetScroll: false})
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
            params={{_splat: 'source'}}
            className="text-sm font-medium text-fd-primary underline-offset-4 hover:underline"
          >
            How the toolchain builds →
          </Link>
        </header>
        <ShowcaseBrowser
          selected={selected}
          onSelect={onSelect}
          hintDismissed={hintDismissed}
          onDismissHint={onDismissHint}
        />
      </main>
    </HomeLayout>
  )
}
