import type {ReferenceDocsPayload, ReferenceModule} from './reference'

function exampleMarkdown(payload: ReferenceDocsPayload): string {
  const body = payload.body.replace(/\n$/, '')
  const name = payload.attrs.name
  const header = name ? `${name}:\n\n` : ''
  return `${header}\`\`\`\n${body}\n\`\`\``
}

function calloutMarkdown(payload: ReferenceDocsPayload, kind: 'NOTE' | 'WARNING'): string {
  const quoted = payload.body
    .trim()
    .split('\n')
    .map((line) => `> ${line}`)
    .join('\n')
  return `> [!${kind}]\n${quoted}`
}

function payloadMarkdown(payload: ReferenceDocsPayload): string {
  if (payload.directive === 'example') return exampleMarkdown(payload)
  if (payload.directive === 'note') return calloutMarkdown(payload, 'NOTE')
  if (payload.directive === 'warning') return calloutMarkdown(payload, 'WARNING')
  return payload.body.trim()
}

export function referenceModuleMarkdown(module: ReferenceModule): string {
  const lines: string[] = [`# ${module.title}`]
  if (module.description) lines.push('', module.description)
  if (module.deps.length > 0) lines.push('', `Depends on: ${module.deps.join(', ')}`)
  if (module.preambleBody) lines.push('', module.preambleBody.trim())

  for (const section of module.sections) {
    if (section.heading) {
      const level = '#'.repeat(Math.min(6, Math.max(2, section.heading.level)))
      lines.push('', `${level} ${section.heading.text}`)
    }
    for (const payload of section.docs) {
      lines.push('', payloadMarkdown(payload))
    }
    if (section.guarantees.length > 0) {
      lines.push('', `Pinned guarantees for this section (${section.guarantees.length}):`)
      for (const guarantee of section.guarantees) lines.push(`- ${guarantee.name}`)
    }
  }

  return `${lines.join('\n').trim()}\n`
}
