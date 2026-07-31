import {createFileRoute, notFound} from '@tanstack/react-router'
import {createServerFn} from '@tanstack/react-start'
import {DocsLayout} from 'fumadocs-ui/layouts/docs'
import {DocsBody, DocsDescription, DocsPage, DocsTitle} from 'fumadocs-ui/layouts/docs/page'
import {useFumadocsLoader} from 'fumadocs-core/source/client'
import {baseOptions} from '@/lib/layout.shared'
import {source} from '@/lib/source'
import {referenceModule} from '@/lib/reference'
import {ReferenceMarkdown} from '@/components/reference/reference-markdown'
import {ReferenceSection} from '@/components/reference/reference-section'

const serverLoader = createServerFn({
  method: 'GET',
})
  .validator((moduleName: string) => moduleName)
  .handler(async ({data: moduleName}) => {
    const module = referenceModule(moduleName)
    if (!module) throw notFound()
    return {
      module,
      pageTree: await source.serializePageTree(source.getPageTree()),
    }
  })

export const Route = createFileRoute('/docs/reference/$module')({
  component: Page,
  loader: async ({params}) => serverLoader({data: params.module}),
})

function Page() {
  const data = Route.useLoaderData()
  const {pageTree} = useFumadocsLoader(data)
  const {module} = data

  return (
    <DocsLayout {...baseOptions()} tree={pageTree}>
      <DocsPage>
        <DocsTitle>{module.title}</DocsTitle>
        {module.description ? <DocsDescription>{module.description}</DocsDescription> : null}
        <DocsBody>
          {module.preambleBody ? <ReferenceMarkdown body={module.preambleBody} /> : null}
          {module.sections.map((section) => (
            <ReferenceSection key={section.lines.join('-')} section={section} />
          ))}
        </DocsBody>
      </DocsPage>
    </DocsLayout>
  )
}
