import {execFileSync} from 'node:child_process'
import {mkdirSync, readFileSync, readdirSync, writeFileSync} from 'node:fs'
import {dirname, join, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const siteRoot = join(here, '..')
const repoRoot = resolve(siteRoot, '..', '..')
const fixturePath = join(siteRoot, 'src', 'fixtures', 'reference.json')
const outDir = join(siteRoot, 'content', 'docs', 'reference')
const sourcesGenPath = join(siteRoot, 'src', 'lib', 'reference-sources.gen.ts')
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
  lines.push('---')
  return lines.join('\n')
}

function escapeMdxProse(text: string): string {
  return text.replace(/[<{]/g, (char) => `\\${char}`)
}

function fenceRun(body: string, char: string): number {
  const runs = body.match(new RegExp(`${char}{3,}`, 'g')) ?? []
  const longest = runs.reduce((max, run) => Math.max(max, run.length), char === '`' ? 3 : 3)
  return longest + 1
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
  const open = name ? `${fence}example{name="${name.replace(/"/g, '&quot;')}"}` : `${fence}example`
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

function guaranteesProp(guarantees: ReferenceGuarantee[]): string {
  return JSON.stringify(guarantees.map((g) => ({name: g.name, id: g.id})))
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
  if (section.guarantees.length > 0) {
    body.push(`<ReferenceGuarantees guarantees={${guaranteesProp(section.guarantees)}} />`)
  }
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

function renderMeta(fixture: ReferenceFixture): string {
  const pages = fixture.order.filter((name) => fixture.modules.some((module) => module.name === name))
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
  claim: 'whole' | 'range'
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
          claim: file.claim,
        })),
      ])
    }
  }
  const lines = [
    '// GENERATED by scripts/generate-mdx.ts from src/fixtures/reference.json. Do not edit by hand.',
    `// ${GEN_SENTINEL}: this file is server-only. It carries full source-code excerpts and must`,
    '// never appear in a client bundle. See test/reference-sources-server-only.test.ts.',
    '',
    'export interface ReferenceSource {',
    '  path: string',
    '  lines: [number, number] | null',
    '  code: string | null',
    '  truncated: boolean',
    "  claim: 'whole' | 'range'",
    '}',
    '',
    `export const gitSha = ${JSON.stringify(fixture.gitSha)}`,
    '',
    'export const sectionSources: Record<string, ReferenceSource[]> = {',
    ...entries.map(([id, sources]) => `  ${JSON.stringify(id)}: ${JSON.stringify(sources)},`),
    '}',
    '',
  ]
  return `${lines.join('\n')}\n`
}

export function generateFiles(): Map<string, string> {
  const fixture = readFixture()
  const files = new Map<string, string>()
  files.set('meta.json', renderMeta(fixture))
  for (const name of fixture.order) {
    const module = fixture.modules.find((candidate) => candidate.name === name)
    if (!module) continue
    files.set(`${module.name}.mdx`, renderModule(module))
  }
  return files
}

export function generateSourcesGen(): string {
  return renderSourcesGen(readFixture())
}

function writeAll(files: Map<string, string>): void {
  mkdirSync(outDir, {recursive: true})
  for (const [name, content] of files) writeFileSync(join(outDir, name), content, 'utf8')
  const keep = new Set(files.keys())
  for (const existing of readdirSync(outDir)) {
    if (!keep.has(existing)) {
      throw new Error(`generate-mdx: refusing to leave orphan ${existing} in ${outDir}, delete it or rerun`)
    }
  }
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
    if (failures > 0) {
      process.stdout.write(
        `generate-mdx --check: ${String(failures)} stale/orphan file(s). Regenerate with:\n\n  ${REGEN_COMMAND}\n\n`,
      )
      process.exitCode = 1
      return
    }
    process.stdout.write(`generate-mdx --check: ${String(files.size + 1)} file(s) up to date\n`)
    return
  }
  writeAll(files)
  writeFileSync(sourcesGenPath, sourcesGen, 'utf8')
  process.stdout.write(`generate-mdx: wrote ${String(files.size)} content file(s) and reference-sources.gen.ts\n`)
}

main()
