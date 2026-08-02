import {mkdir, readdir, rm, writeFile} from 'node:fs/promises'
import {dirname, join, resolve} from 'node:path'
import {existsSync} from 'node:fs'
import {fetchEnvelopeDirect} from './reference-envelope.server'
import {parseReferenceModules, referenceModuleTitle, type ReferenceModule} from './reference-envelope-types'
import {REFERENCE_SECTION_CLOSE, referenceSectionOpen} from './remark-reference-hover'

function findRepoRoot(from: string): string {
  let dir = from
  while (true) {
    if (existsSync(resolve(dir, 'pnpm-workspace.yaml'))) return dir
    const parent = dirname(dir)
    if (parent === dir) return from
    dir = parent
  }
}

const repoRoot = findRepoRoot(process.cwd())
const referenceDir = join(repoRoot, 'apps/site/content/docs/reference')

function frontmatter(fields: Record<string, string>): string {
  const lines = Object.entries(fields).map(([key, value]) => `${key}: ${JSON.stringify(value)}`)
  return `---\n${lines.join('\n')}\n---\n\n`
}

function skipBlankLines(lines: readonly string[], from: number): number {
  let cursor = from
  while (cursor < lines.length && lines[cursor]?.trim() === '') cursor += 1
  return cursor
}

function modulePreamble(module: ReferenceModule): string {
  const lines = module.markdown.trim().split('\n')
  const afterTitle = skipBlankLines(lines, lines[0]?.startsWith('# ') === true ? 1 : 0)
  const rest = lines.slice(afterTitle)
  const description = module.description.trim()
  if (description.length === 0) return rest.join('\n').trim()
  const blank = rest.findIndex((line) => line.trim() === '')
  const end = blank === -1 ? rest.length : blank
  const firstParagraph = rest
    .slice(0, end)
    .map((line) => line.trim())
    .join(' ')
  if (firstParagraph !== description) return rest.join('\n').trim()
  return rest.slice(skipBlankLines(rest, end)).join('\n').trim()
}

function sectionBody(module: ReferenceModule): string {
  const parts: string[] = []
  const preamble = modulePreamble(module)
  if (preamble.length > 0) parts.push(preamble)
  for (const section of module.sections) {
    for (const fence of section.fences) {
      const body = fence.markdown.trim()
      if (body.length === 0) continue
      parts.push(`${referenceSectionOpen(fence.id)}\n\n${body}\n\n${REFERENCE_SECTION_CLOSE}`)
    }
  }
  return `${parts.join('\n\n')}\n`
}

function isDocumented(module: ReferenceModule): boolean {
  if (modulePreamble(module).length > 0) return true
  return module.sections.some((section) => section.fences.some((fence) => fence.markdown.trim().length > 0))
}

function moduleFile(module: ReferenceModule): string {
  const title = referenceModuleTitle(module)
  const front = frontmatter({
    title,
    description: module.description,
    promptPath: module.promptPath,
  })
  return `${front}${sectionBody(module)}`
}

function indexFile(modules: readonly ReferenceModule[]): string {
  const front = frontmatter({
    title: 'Reference',
    description: 'Every module that carries docs fences, generated from napl q.',
  })
  const cards = modules
    .map((module) => {
      const title = referenceModuleTitle(module)
      const description =
        module.description.length > 0 ? ` description="${module.description.replace(/"/g, '&quot;')}"` : ''
      return `  <Card title="${title.replace(/"/g, '&quot;')}"${description} href="/docs/reference/${module.name}" />`
    })
    .join('\n')
  return `${front}<Cards>\n${cards}\n</Cards>\n`
}

function metaFile(modules: readonly ReferenceModule[]): string {
  const pages = ['index', ...modules.map((module) => module.name)].map((name) => JSON.stringify(name)).join(', ')
  return `{\n  "title": "Reference",\n  "pages": [${pages}]\n}\n`
}

export async function writeReferenceContent(): Promise<ReferenceModule[]> {
  const envelope = await fetchEnvelopeDirect()
  const modules = parseReferenceModules(envelope).filter(isDocumented)
  await mkdir(referenceDir, {recursive: true})
  const existing = await readdir(referenceDir).catch(() => [])
  await Promise.all(existing.map((entry) => rm(join(referenceDir, entry))))
  await writeFile(join(referenceDir, 'meta.json'), metaFile(modules))
  await writeFile(join(referenceDir, 'index.mdx'), indexFile(modules))
  await Promise.all(modules.map((module) => writeFile(join(referenceDir, `${module.name}.md`), moduleFile(module))))
  return modules
}
