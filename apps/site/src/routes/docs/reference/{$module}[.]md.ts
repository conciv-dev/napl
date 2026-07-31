import {createFileRoute, notFound} from '@tanstack/react-router'
import {referenceModule} from '@/lib/reference'
import {referenceModuleMarkdown} from '@/lib/reference-markdown-export'

export const Route = createFileRoute('/docs/reference/{$module}.md')({
  server: {
    handlers: {
      GET: async ({params}) => {
        const module = referenceModule(params.module)
        if (!module) throw notFound()

        return new Response(referenceModuleMarkdown(module), {
          headers: {
            'Content-Type': 'text/markdown',
          },
        })
      },
    },
  },
})
