import {createFileRoute, notFound} from '@tanstack/react-router'
import {createServerFn} from '@tanstack/react-start'
import {DocsLayout} from 'fumadocs-ui/layouts/docs'
import {
  DocsBody,
  DocsDescription,
  DocsPage,
  DocsTitle,
  MarkdownCopyButton,
  ViewOptionsPopover,
} from 'fumadocs-ui/layouts/docs/page'
import {useFumadocsLoader} from 'fumadocs-core/source/client'
import {baseOptions} from '@/lib/layout.shared'
import {source} from '@/lib/source'
import {referenceGitSha, referenceModule} from '@/lib/reference'
import {gitConfig} from '@/lib/shared'
import {pageMeta} from '@/lib/seo'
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
  head: ({loaderData}) => {
    if (!loaderData) return {}
    return {
      meta: pageMeta({
        title: loaderData.module.title,
        description: loaderData.module.description ?? loaderData.module.title,
      }),
    }
  },
})

function Page() {
  const data = Route.useLoaderData()
  const {pageTree} = useFumadocsLoader(data)
  const {module} = data
  const markdownUrl = `/docs/reference/${module.name}.md`
  const preambleRange = module.preambleLines
  const githubUrl = preambleRange
    ? `https://github.com/${gitConfig.user}/${gitConfig.repo}/blob/${referenceGitSha()}/${module.promptPath}#L${preambleRange[0]}-L${preambleRange[1]}`
    : `https://github.com/${gitConfig.user}/${gitConfig.repo}/blob/${referenceGitSha()}/${module.promptPath}`

  return (
    <DocsLayout {...baseOptions()} tree={pageTree}>
      <DocsPage toc={module.toc}>
        <DocsTitle>{module.title}</DocsTitle>
        {module.description ? <DocsDescription>{module.description}</DocsDescription> : null}
        {module.deps.length > 0 ? (
          <p className="-mt-2 mb-4 text-sm text-[var(--fd-muted-foreground)]">Depends on: {module.deps.join(', ')}</p>
        ) : null}
        <div className="flex flex-row items-center gap-2 border-b -mt-4 pb-6">
          <MarkdownCopyButton markdownUrl={markdownUrl} />
          <ViewOptionsPopover markdownUrl={markdownUrl} githubUrl={githubUrl} />
        </div>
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
