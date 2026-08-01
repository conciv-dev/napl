import {execFileSync} from 'node:child_process'
import {mkdirSync, readFileSync, readdirSync, unlinkSync, writeFileSync} from 'node:fs'
import {dirname, join, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const siteRoot = join(here, '..')
const repoRoot = resolve(siteRoot, '..', '..')
const fixturePath = join(siteRoot, 'src', 'fixtures', 'reference.json')
const outDir = join(siteRoot, 'content', 'docs', 'reference')
const sourcesGenPath = join(siteRoot, 'src', 'lib', 'reference-sources.gen.ts')
const gitShaGenPath = join(siteRoot, 'src', 'lib', 'reference-git-sha.gen.ts')
const oxfmtBin = join(repoRoot, 'node_modules', '.bin', 'oxfmt')
export const REGEN_COMMAND = 'node --experimental-strip-types apps/site/scripts/generate-mdx.ts'

function formatJson(content: string, filename: string): string {
  return execFileSync(oxfmtBin, ['--stdin-filepath', filename], {input: content, encoding: 'utf8'})
}

interface DocsPayload {
  directive: string
  attrs: Record<string, string>
  lines: [number, number]
  body: string
}

interface ReferenceFileRef {
  path: string
  claim: 'whole' | 'range'
  lines: [number, number] | null
  code: string | null
  truncated: boolean
  truncatedAtLine: number | null
}

interface ReferenceGuarantee {
  name: string
  id: string
}

interface ReferenceSection {
  id: string
  heading: {text: string; level: number; id: string} | null
  lines: [number, number]
  docs: DocsPayload[]
  guarantees: ReferenceGuarantee[]
  files: ReferenceFileRef[]
  stale: boolean
}

interface ReferenceModule {
  name: string
  title: string
  description: string | null
  preambleBody: string | null
  promptPath: string
  preambleLines: [number, number] | null
  deps: string[]
  sections: ReferenceSection[]
}

interface ReferenceFixture {
  gitSha: string
  order: string[]
  modules: ReferenceModule[]
}

function readFixture(): ReferenceFixture {
  return JSON.parse(readFileSync(fixturePath, 'utf8')) as ReferenceFixture
}

function frontmatter(module: ReferenceModule): string {
  const lines = ['---', `title: ${JSON.stringify(module.title)}`]
  if (module.description) lines.push(`description: ${JSON.stringify(module.description)}`)
  lines.push(`promptPath: ${JSON.stringify(module.promptPath)}`)
  if (module.preambleLines) lines.push(`preambleLines: [${module.preambleLines[0]}, ${module.preambleLines[1]}]`)
  lines.push('---')
  return lines.join('\n')
}

interface ProseSegmentPart {
  text: string
  isCode: boolean
}

function splitCodeSpans(segment: string): ProseSegmentPart[] {
  const parts: ProseSegmentPart[] = []
  let cursor = 0
  while (cursor < segment.length) {
    const openMatch = /`+/.exec(segment.slice(cursor))
    if (!openMatch) {
      parts.push({text: segment.slice(cursor), isCode: false})
      break
    }
    const openStart = cursor + openMatch.index
    if (openStart > cursor) parts.push({text: segment.slice(cursor, openStart), isCode: false})
    const openLen = openMatch[0].length
    const contentStart = openStart + openLen
    const closer = new RegExp(`\`{${String(openLen)}}(?!\`)`)
    const closeMatch = closer.exec(segment.slice(contentStart))
    if (!closeMatch) {
      parts.push({text: segment.slice(openStart, contentStart), isCode: false})
      cursor = contentStart
      continue
    }
    const closeEnd = contentStart + closeMatch.index + openLen
    parts.push({text: segment.slice(openStart, closeEnd), isCode: true})
    cursor = closeEnd
  }
  return parts
}

function escapeProseSegment(segment: string): string {
  return splitCodeSpans(segment)
    .map((part) => (part.isCode ? part.text : part.text.replace(/[<{]/g, (char) => `\\${char}`)))
    .join('')
}

export function escapeMdxProse(text: string): string {
  const lines = text.split('\n')
  const out: string[] = []
  let fenceDelimiter: string | null = null
  for (const line of lines) {
    const fenceMatch = /^\s*(`{3,}|~{3,})/.exec(line)
    const fenceRunText = fenceMatch?.[1] ?? null
    if (fenceDelimiter) {
      out.push(line)
      if (fenceRunText && fenceRunText[0] === fenceDelimiter[0] && fenceRunText.length >= fenceDelimiter.length) {
        fenceDelimiter = null
      }
      continue
    }
    if (fenceRunText) {
      fenceDelimiter = fenceRunText
      out.push(line)
      continue
    }
    out.push(escapeProseSegment(line))
  }
  return out.join('\n')
}

export function fenceRun(body: string, char: string): number {
  const runs = body.match(new RegExp(`${char}{3,}`, 'g')) ?? []
  const longest = runs.reduce((max, run) => Math.max(max, run.length), char === '`' ? 3 : 3)
  return longest + 1
}

export function sanitizeDirectiveName(name: string): string {
  if (/[{}\\]/.test(name)) {
    throw new Error(`directive name attribute contains disallowed characters: ${JSON.stringify(name)}`)
  }
  return name.replace(/"/g, '&quot;')
}

function isCliInvocation(body: string): boolean {
  const trimmed = body.trim()
  return trimmed.startsWith('napl ') || trimmed.startsWith('napl\n')
}

function docsBlock(payload: DocsPayload): string {
  const body = payload.body.replace(/\n+$/, '')
  if (body.trim().length === 0) return ''
  const fence = ':'.repeat(fenceRun(body, ':'))
  return [`${fence}docs`, escapeMdxProse(body), fence].join('\n')
}

function exampleBlock(payload: DocsPayload): string {
  const code = payload.body.replace(/\n+$/, '')
  const cli = isCliInvocation(code)
  const lang = cli ? 'bash' : 'napl'
  const rendered = cli
    ? code
        .split('\n')
        .map((line) => `$ ${line}`)
        .join('\n')
    : code
  const name = payload.attrs.name
  const fence = ':'.repeat(fenceRun(code, ':'))
  const codeFence = '`'.repeat(fenceRun(rendered, '`'))
  const open = name ? `${fence}example{name="${sanitizeDirectiveName(name)}"}` : `${fence}example`
  return [open, '', codeFence + lang, rendered, codeFence, '', fence].join('\n')
}

function calloutBlock(payload: DocsPayload, name: 'note' | 'warning'): string {
  const body = payload.body.replace(/\n+$/, '')
  const fence = ':'.repeat(fenceRun(body, ':'))
  return [`${fence}${name}`, escapeMdxProse(body), fence].join('\n')
}

function directiveBlock(payload: DocsPayload): string {
  if (payload.directive === 'docs') return docsBlock(payload)
  if (payload.directive === 'example') return exampleBlock(payload)
  if (payload.directive === 'note') return calloutBlock(payload, 'note')
  if (payload.directive === 'warning') return calloutBlock(payload, 'warning')
  if (payload.directive.startsWith('x-')) return ''

  const body = payload.body.replace(/\n+$/, '')
  const fence = ':'.repeat(fenceRun(body, ':'))
  return [`${fence}${payload.directive}`, escapeMdxProse(body), fence].join('\n')
}

function tableCell(text: string): string {
  return escapeProseSegment(text).replace(/\|/g, '\\|')
}

function guaranteesTable(guarantees: ReferenceGuarantee[]): string {
  if (guarantees.length === 0) return ''
  const rows = guarantees.map(
    (g) => `| <span id=${JSON.stringify(g.id)} className="scroll-mt-28">${tableCell(g.name)}</span> | Pinned |`,
  )
  return [
    `Pinned guarantees for this section (${guarantees.length}):`,
    '',
    '| Guarantee | Status |',
    '| --- | --- |',
    ...rows,
  ].join('\n')
}

function sectionBlock(section: ReferenceSection): string {
  const parts: string[] = []
  if (section.heading) {
    const hashes = section.heading.level >= 3 ? '###' : '##'
    parts.push(`${hashes} ${section.heading.text}`)
  }
  const body: string[] = []
  for (const payload of section.docs) {
    const block = directiveBlock(payload)
    if (block.trim().length > 0) body.push(block)
  }
  const table = guaranteesTable(section.guarantees)
  if (table) body.push(table)
  parts.push(
    [`<ReferenceHover sectionId=${JSON.stringify(section.id)}>`, '', body.join('\n\n'), '', '</ReferenceHover>'].join(
      '\n',
    ),
  )
  return parts.join('\n\n')
}

function renderModule(module: ReferenceModule): string {
  const parts: string[] = [frontmatter(module)]
  if (module.deps.length > 0) parts.push(`Depends on: ${module.deps.join(', ')}`)
  if (module.preambleBody) parts.push(escapeMdxProse(module.preambleBody.replace(/\n+$/, '')))
  for (const section of module.sections) parts.push(sectionBlock(section))
  return `${parts.join('\n\n')}\n`
}

function renderIndex(orderedModules: ReferenceModule[]): string {
  const parts = [
    [
      '---',
      `title: ${JSON.stringify('Reference')}`,
      `description: ${JSON.stringify('Every module that carries docs fences, generated from napl q.')}`,
      '---',
    ].join('\n'),
  ]
  const cards = orderedModules.map((module) => {
    const attrs = [`title=${JSON.stringify(module.title)}`, `href=${JSON.stringify(`/docs/reference/${module.name}`)}`]
    if (module.description) attrs.push(`description=${JSON.stringify(module.description)}`)
    return `  <Card ${attrs.join(' ')} />`
  })
  parts.push(['<Cards>', ...cards, '</Cards>'].join('\n'))
  return `${parts.join('\n\n')}\n`
}

function renderMeta(fixture: ReferenceFixture): string {
  const pages = ['index', ...fixture.order.filter((name) => fixture.modules.some((module) => module.name === name))]
  const raw = `${JSON.stringify({title: 'Reference', pages}, null, 2)}\n`
  return formatJson(raw, 'meta.json')
}

const GEN_SENTINEL = 'REFERENCE_SOURCES_GEN_SERVER_ONLY_SENTINEL'
export {GEN_SENTINEL}

interface GenSource {
  path: string
  lines: [number, number] | null
  code: string | null
  truncated: boolean
  truncatedAtLine: number | null
  claim: 'whole' | 'range'
  stale: boolean
}

function renderSourcesGen(fixture: ReferenceFixture): string {
  const entries: Array<[string, GenSource[]]> = []
  for (const module of fixture.modules) {
    for (const section of module.sections) {
      entries.push([
        section.id,
        section.files.map((file) => ({
          path: file.path,
          lines: file.lines,
          code: file.code,
          truncated: file.truncated,
          truncatedAtLine: file.truncatedAtLine,
          claim: file.claim,
          stale: section.stale,
        })),
      ])
    }
  }
  const lines = [
    '// GENERATED by scripts/generate-mdx.ts from src/fixtures/reference.json. Do not edit by hand.',
    `// ${GEN_SENTINEL}: this file is server-only. It carries full source-code excerpts and must`,
    '// never appear in a client bundle. See test/validators/reference-sources-server-only.test.ts.',
    '',
    "import '@tanstack/react-start/server-only'",
    '',
    'export interface ReferenceSource {',
    '  path: string',
    '  lines: [number, number] | null',
    '  code: string | null',
    '  truncated: boolean',
    '  truncatedAtLine: number | null',
    "  claim: 'whole' | 'range'",
    '  stale: boolean',
    '}',
    '',
    'export const sectionSources: Record<string, ReferenceSource[]> = {',
    ...entries.map(([id, sources]) => `  ${JSON.stringify(id)}: ${JSON.stringify(sources)},`),
    '}',
    '',
  ]
  return `${lines.join('\n')}\n`
}

function renderGitShaGen(fixture: ReferenceFixture): string {
  const lines = [
    '// GENERATED by scripts/generate-mdx.ts from src/fixtures/reference.json. Do not edit by hand.',
    '// This file is client-safe: it carries only the pinned commit sha, never source excerpts.',
    '',
    `export const gitSha = ${JSON.stringify(fixture.gitSha)}`,
    '',
  ]
  return `${lines.join('\n')}\n`
}

export function generateFiles(): Map<string, string> {
  const fixture = readFixture()
  const files = new Map<string, string>()
  files.set('meta.json', renderMeta(fixture))
  const orderedModules: ReferenceModule[] = []
  for (const name of fixture.order) {
    const module = fixture.modules.find((candidate) => candidate.name === name)
    if (!module) continue
    orderedModules.push(module)
    files.set(`${module.name}.mdx`, renderModule(module))
  }
  files.set('index.mdx', renderIndex(orderedModules))
  return files
}

export function generateSourcesGen(): string {
  return renderSourcesGen(readFixture())
}

export function generateGitShaGen(): string {
  return renderGitShaGen(readFixture())
}

function writeAll(files: Map<string, string>): string[] {
  mkdirSync(outDir, {recursive: true})
  for (const [name, content] of files) writeFileSync(join(outDir, name), content, 'utf8')
  const keep = new Set(files.keys())
  const orphans: string[] = []
  for (const existing of readdirSync(outDir)) {
    if (!keep.has(existing)) {
      unlinkSync(join(outDir, existing))
      orphans.push(existing)
    }
  }
  return orphans
}

function checkAll(files: Map<string, string>): number {
  let existing: string[] = []
  try {
    existing = readdirSync(outDir)
  } catch {
    process.stdout.write(`generate-mdx --check: ${outDir} missing\n`)
    return 1
  }
  let failures = 0
  for (const [name, content] of files) {
    let actual = ''
    try {
      actual = readFileSync(join(outDir, name), 'utf8')
    } catch {
      process.stdout.write(`generate-mdx --check: missing ${name}\n`)
      failures += 1
      continue
    }
    if (actual !== content) {
      process.stdout.write(`generate-mdx --check: stale ${name}\n`)
      failures += 1
    }
  }
  for (const name of existing) {
    if (!files.has(name)) {
      process.stdout.write(`generate-mdx --check: orphan ${name}\n`)
      failures += 1
    }
  }
  return failures
}

function main(): void {
  const files = generateFiles()
  const sourcesGen = generateSourcesGen()
  const gitShaGen = generateGitShaGen()
  if (process.argv.includes('--check')) {
    let failures = checkAll(files)
    let actualGen = ''
    try {
      actualGen = readFileSync(sourcesGenPath, 'utf8')
    } catch {
      actualGen = ''
    }
    if (actualGen !== sourcesGen) {
      process.stdout.write('generate-mdx --check: stale reference-sources.gen.ts\n')
      failures += 1
    }
    let actualShaGen = ''
    try {
      actualShaGen = readFileSync(gitShaGenPath, 'utf8')
    } catch {
      actualShaGen = ''
    }
    if (actualShaGen !== gitShaGen) {
      process.stdout.write('generate-mdx --check: stale reference-git-sha.gen.ts\n')
      failures += 1
    }
    if (failures > 0) {
      process.stdout.write(
        `generate-mdx --check: ${String(failures)} stale/orphan file(s). Regenerate with:\n\n  ${REGEN_COMMAND}\n\n`,
      )
      process.exitCode = 1
      return
    }
    process.stdout.write(`generate-mdx --check: ${String(files.size + 2)} file(s) up to date\n`)
    return
  }
  const orphans = writeAll(files)
  writeFileSync(sourcesGenPath, sourcesGen, 'utf8')
  writeFileSync(gitShaGenPath, gitShaGen, 'utf8')
  for (const orphan of orphans) process.stdout.write(`generate-mdx: deleted orphan ${orphan}\n`)
  process.stdout.write(
    `generate-mdx: wrote ${String(files.size)} content file(s), reference-sources.gen.ts, and reference-git-sha.gen.ts\n`,
  )
}

if (fileURLToPath(import.meta.url) === resolve(process.argv[1] ?? '')) {
  main()
}
