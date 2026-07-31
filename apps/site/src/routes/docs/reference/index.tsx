import {createFileRoute} from '@tanstack/react-router'
import {createServerFn} from '@tanstack/react-start'
import {DocsLayout} from 'fumadocs-ui/layouts/docs'
import {DocsBody, DocsDescription, DocsPage, DocsTitle} from 'fumadocs-ui/layouts/docs/page'
import {Card} from 'fumadocs-ui/components/card'
import {useFumadocsLoader} from 'fumadocs-core/source/client'
import {baseOptions} from '@/lib/layout.shared'
import {source} from '@/lib/source'
import {referenceModules, referenceOrder} from '@/lib/reference'
import {pageMeta} from '@/lib/seo'

const TITLE = 'Reference'
const DESCRIPTION = 'Every module that carries docs fences, generated from napl q.'

const serverLoader = createServerFn({method: 'GET'}).handler(async () => ({
  modules: referenceOrder()
    .map((name) => referenceModules().find((module) => module.name === name))
    .filter((module) => module !== undefined),
  pageTree: await source.serializePageTree(source.getPageTree()),
}))

export const Route = createFileRoute('/docs/reference/')({
  component: Page,
  loader: async () => serverLoader(),
  head: () => ({
    meta: pageMeta({title: TITLE, description: DESCRIPTION}),
  }),
})

function Page() {
  const data = Route.useLoaderData()
  const {pageTree} = useFumadocsLoader(data)
  const {modules} = data

  return (
    <DocsLayout {...baseOptions()} tree={pageTree}>
      <DocsPage>
        <DocsTitle>{TITLE}</DocsTitle>
        <DocsDescription>{DESCRIPTION}</DocsDescription>
        <DocsBody>
          {modules.map((module) => (
            <Card
              key={module.name}
              title={module.title}
              description={module.description ?? undefined}
              href={`/docs/reference/${module.name}`}
            >
              {module.deps.length > 0 ? `Depends on: ${module.deps.join(', ')}` : null}
            </Card>
          ))}
        </DocsBody>
      </DocsPage>
    </DocsLayout>
  )
}
