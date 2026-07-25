import {createFileRoute, Link} from '@tanstack/react-router'
import {HomeLayout} from 'fumadocs-ui/layouts/home'
import {baseOptions} from '@/lib/layout.shared'
import {ShowcaseBrowser} from '@/components/showcase/showcase-browser'

export const Route = createFileRoute('/source')({
  component: Source,
})

function Source() {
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
        <ShowcaseBrowser />
      </main>
    </HomeLayout>
  )
}
