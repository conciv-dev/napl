import {createFileRoute} from '@tanstack/react-router'
import {source, getLLMText} from '@/lib/source'
import {referenceModules} from '@/lib/reference'
import {referenceModuleMarkdown} from '@/lib/reference-markdown-export'

export const Route = createFileRoute('/llms-full.txt')({
  server: {
    handlers: {
      GET: async () => {
        const scan = source.getPages().map(getLLMText)
        const scanned = await Promise.all(scan)
        const reference = referenceModules().map(
          (module) => `# ${module.title} (/docs/reference/${module.name})\n\n${referenceModuleMarkdown(module)}`,
        )
        return new Response([...scanned, ...reference].join('\n\n'))
      },
    },
  },
})
