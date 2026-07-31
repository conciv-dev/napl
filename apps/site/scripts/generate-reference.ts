import {execFile, spawn} from 'node:child_process'
import {mkdir, readFile, writeFile} from 'node:fs/promises'
import {dirname, join, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'
import {promisify} from 'node:util'
import GithubSlugger from 'github-slugger'

const run = promisify(execFile)

const runWithStdin = (bin: string, args: string[], cwd: string, input: string): Promise<string> =>
  new Promise((resolvePromise, rejectPromise) => {
    const child = spawn(bin, args, {cwd})
    let stdout = ''
    let stderr = ''
    child.stdout.on('data', (chunk: Buffer) => {
      stdout += chunk.toString('utf8')
    })
    child.stderr.on('data', (chunk: Buffer) => {
      stderr += chunk.toString('utf8')
    })
    child.on('error', rejectPromise)
    child.on('close', (code) => {
      if (code === 0) {
        resolvePromise(stdout)
      } else {
        rejectPromise(new Error(`${bin} ${args.join(' ')} exited ${String(code)}: ${stderr}`))
      }
    })
    child.stdin.write(input)
    child.stdin.end()
  })

const here = dirname(fileURLToPath(import.meta.url))
const siteRoot = resolve(here, '..')
const repoRoot = resolve(here, '../../..')
const outFile = join(siteRoot, 'src/fixtures/reference.json')
const naplBin = process.env.NAPL_BIN ?? 'napl'
const PREVIEW_LINES = 12
export const REGEN_COMMAND = 'node --experimental-strip-types apps/site/scripts/generate-reference.ts'

interface DocsPayload {
  directive: string
  attrs: Record<string, string>
  lines: [number, number]
  body: string
}

interface DocumentFileRef {
  path?: string
  promptPath?: string
  claim: 'whole' | 'range'
  lines?: [number, number]
}

interface DocumentSection {
  module: string
  lines: [number, number]
  docs: DocsPayload[]
  files: DocumentFileRef[]
  cases: Array<{name: string}>
}

interface DocumentOutlineEntry {
  text: string
  level: number
  line: number
}

interface DocumentModule {
  name: string
  promptPath: string
  deps: string[]
  docs: DocsPayload[]
  outline: DocumentOutlineEntry[]
  sections: DocumentSection[]
}

interface CanonicalDocument {
  modules: DocumentModule[]
}

interface ReferenceFileRef {
  path: string
  claim: 'whole' | 'range'
  lines: [number, number] | null
  preview: string | null
}

interface ReferenceToc {
  title: string
  url: string
  depth: number
}

interface ReferenceGuarantee {
  name: string
  id: string
}

interface ReferenceSection {
  heading: {text: string; level: number; id: string} | null
  lines: [number, number]
  docs: DocsPayload[]
  guarantees: ReferenceGuarantee[]
  files: ReferenceFileRef[]
}

interface ReferenceModule {
  name: string
  title: string
  description: string | null
  preambleBody: string | null
  promptPath: string
  preambleLines: [number, number] | null
  deps: string[]
  toc: ReferenceToc[]
  sections: ReferenceSection[]
}

interface ReferenceFixture {
  gitSha: string
  order: string[]
  modules: ReferenceModule[]
}

const naplQ = async (expr: string): Promise<unknown> => {
  const {stdout} = await run(naplBin, ['q', expr, '--working-tree'], {
    cwd: repoRoot,
    maxBuffer: 64 * 1024 * 1024,
  })
  return JSON.parse(stdout)
}

const naplPromptBytes = async (path: string, lines: [number, number]): Promise<string> =>
  runWithStdin(naplBin, ['prompt', '--bytes', '--working-tree'], repoRoot, `${JSON.stringify({path, lines})}\n`)

const gitHead = async (): Promise<string> => {
  const {stdout} = await run('git', ['rev-parse', 'HEAD'], {cwd: repoRoot})
  return stdout.trim()
}

const headingFor = (outline: DocumentOutlineEntry[], sectionStart: number): {text: string; level: number} | null => {
  let best: DocumentOutlineEntry | null = null
  for (const entry of outline) {
    if (entry.line > sectionStart) continue
    if (best === null || entry.line > best.line) best = entry
  }
  return best ? {text: best.text, level: best.level} : null
}

const totalDocsCount = (module: DocumentModule): number =>
  module.docs.length + module.sections.reduce((sum, section) => sum + section.docs.length, 0)

const topoOrder = (modules: DocumentModule[]): string[] => {
  const byName = new Map(modules.map((module) => [module.name, module]))
  const visited = new Set<string>()
  const order: string[] = []

  const visit = (name: string): void => {
    if (visited.has(name)) return
    visited.add(name)
    const module = byName.get(name)
    if (module) {
      for (const dep of module.deps) visit(dep)
    }
    order.push(name)
  }

  for (const module of modules) visit(module.name)
  return order
}

const previewRange = (lines: [number, number]): [number, number] => [
  lines[0],
  Math.min(lines[1], lines[0] + PREVIEW_LINES - 1),
]

const buildFileRefs = async (files: DocumentFileRef[], context: string): Promise<ReferenceFileRef[]> => {
  const out: ReferenceFileRef[] = []
  for (const file of files) {
    const path = file.path ?? file.promptPath
    if (!path) continue
    if (file.claim === 'whole' || !file.lines) {
      out.push({path, claim: 'whole', lines: null, preview: null})
      continue
    }
    try {
      const preview = await naplPromptBytes(path, previewRange(file.lines))
      out.push({path, claim: 'range', lines: file.lines, preview})
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error)
      throw new Error(`${context}: failed to retrieve ${path}:${file.lines[0]}-${file.lines[1]}: ${detail}`, {
        cause: error,
      })
    }
  }
  return out
}

const buildModule = async (module: DocumentModule): Promise<ReferenceModule> => {
  const preamble = module.docs[0] ?? null
  const slugger = new GithubSlugger()
  const toc: ReferenceToc[] = []
  const sections: ReferenceSection[] = []
  for (const section of module.sections) {
    if (section.docs.length === 0) continue
    const rawHeading = headingFor(module.outline, section.lines[0])
    const heading = rawHeading
      ? {text: rawHeading.text, level: rawHeading.level, id: slugger.slug(rawHeading.text)}
      : null
    if (heading) toc.push({title: heading.text, url: `#${heading.id}`, depth: heading.level})
    const context = `module "${module.name}", section "${heading?.text ?? `lines ${section.lines[0]}-${section.lines[1]}`}"`
    sections.push({
      heading,
      lines: section.lines,
      docs: section.docs,
      guarantees: section.cases.map((c) => ({
        name: c.name,
        id: slugger.slug(`${heading?.id ?? module.name}-${c.name}`),
      })),
      files: await buildFileRefs(section.files, context),
    })
  }
  return {
    name: module.name,
    title: preamble?.attrs.title ?? module.name,
    description: preamble?.attrs.description ?? null,
    preambleBody: preamble?.body ?? null,
    promptPath: module.promptPath,
    preambleLines: preamble?.lines ?? null,
    deps: module.deps,
    toc,
    sections,
  }
}

const buildFixture = async (): Promise<ReferenceFixture | null> => {
  const document = (await naplQ('.')) as CanonicalDocument
  const docModules = document.modules.filter((module) => totalDocsCount(module) > 0)

  if (docModules.length === 0) {
    return null
  }

  const order = topoOrder(document.modules).filter((name) => docModules.some((module) => module.name === name))

  const modules: ReferenceModule[] = []
  for (const name of order) {
    const module = docModules.find((candidate) => candidate.name === name)
    if (module) modules.push(await buildModule(module))
  }

  const gitSha = await gitHead()
  return {gitSha, order, modules}
}

const serialize = (fixture: ReferenceFixture): string => `${JSON.stringify(fixture, null, 2)}\n`

const runCheck = async (): Promise<void> => {
  const fixture = await buildFixture()
  if (fixture === null) {
    process.stderr.write('generate-reference --check: zero modules carry docs fences, refusing to compare\n')
    process.exitCode = 1
    return
  }
  const fresh = serialize(fixture)
  let committed: string
  try {
    committed = await readFile(outFile, 'utf8')
  } catch {
    committed = ''
  }
  const freshWithoutSha = fresh.replace(/"gitSha": "[^"]*"/, '"gitSha": "<pinned>"')
  const committedWithoutSha = committed.replace(/"gitSha": "[^"]*"/, '"gitSha": "<pinned>"')
  if (freshWithoutSha === committedWithoutSha) {
    process.stdout.write('generate-reference --check: fixture is up to date\n')
    return
  }
  process.stderr.write(
    `generate-reference --check: src/fixtures/reference.json is stale. Regenerate it with:\n\n  ${REGEN_COMMAND}\n\n`,
  )
  process.exitCode = 1
}

const runWrite = async (): Promise<void> => {
  const fixture = await buildFixture()
  if (fixture === null) {
    process.stderr.write('generate-reference: zero modules carry docs fences, refusing to write an empty fixture\n')
    process.exitCode = 1
    return
  }

  await mkdir(dirname(outFile), {recursive: true})
  await writeFile(outFile, serialize(fixture))

  const sectionCount = fixture.modules.reduce((sum, module) => sum + module.sections.length, 0)
  const payloadCount = fixture.modules.reduce(
    (sum, module) => sum + module.sections.reduce((inner, section) => inner + section.docs.length, 0),
    0,
  )
  process.stdout.write(
    `generate-reference: wrote ${fixture.modules.length} module(s), ${sectionCount} section(s), ${payloadCount} docs payload(s)\n`,
  )
}

const main = async (): Promise<void> => {
  if (process.argv.includes('--check')) {
    await runCheck()
    return
  }
  await runWrite()
}

main().catch((error: unknown) => {
  process.stderr.write(`${error instanceof Error ? (error.stack ?? error.message) : String(error)}\n`)
  process.exitCode = 1
})
