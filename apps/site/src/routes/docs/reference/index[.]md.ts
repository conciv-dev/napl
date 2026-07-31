import {createFileRoute} from '@tanstack/react-router'
import {referenceModules, referenceOrder} from '@/lib/reference'

function referenceIndexMarkdown(): string {
  const modules = referenceOrder()
    .map((name) => referenceModules().find((module) => module.name === name))
    .filter((module) => module !== undefined)
  const lines = [
    '# Reference',
    '',
    'Every module that carries docs fences, generated from napl q.',
    '',
    ...modules.map((module) => `- [${module.title}](/docs/reference/${module.name})`),
  ]
  return `${lines.join('\n')}\n`
}

export const Route = createFileRoute('/docs/reference/index.md')({
  server: {
    handlers: {
      GET: () =>
        new Response(referenceIndexMarkdown(), {
          headers: {
            'Content-Type': 'text/markdown',
          },
        }),
    },
  },
})
