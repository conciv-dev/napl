import {execFile, spawn} from 'node:child_process'
import {mkdir, writeFile} from 'node:fs/promises'
import {dirname, join, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'
import {promisify} from 'node:util'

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
  text: string | null
}

interface ReferenceSection {
  heading: {text: string; level: number} | null
  lines: [number, number]
  docs: DocsPayload[]
  caseNames: string[]
  files: ReferenceFileRef[]
}

interface ReferenceModule {
  name: string
  title: string
  description: string | null
  preambleBody: string | null
  deps: string[]
  sections: ReferenceSection[]
}

interface ReferenceFixture {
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

const buildFileRefs = async (files: DocumentFileRef[]): Promise<ReferenceFileRef[]> => {
  const out: ReferenceFileRef[] = []
  for (const file of files) {
    const path = file.path ?? file.promptPath
    if (!path) continue
    if (file.claim === 'whole' || !file.lines) {
      out.push({path, claim: 'whole', lines: null, text: null})
      continue
    }
    const text = await naplPromptBytes(path, file.lines)
    out.push({path, claim: 'range', lines: file.lines, text})
  }
  return out
}

const buildModule = async (module: DocumentModule): Promise<ReferenceModule> => {
  const preamble = module.docs[0] ?? null
  const sections: ReferenceSection[] = []
  for (const section of module.sections) {
    if (section.docs.length === 0) continue
    sections.push({
      heading: headingFor(module.outline, section.lines[0]),
      lines: section.lines,
      docs: section.docs,
      caseNames: section.cases.map((c) => c.name),
      files: await buildFileRefs(section.files),
    })
  }
  return {
    name: module.name,
    title: preamble?.attrs.title ?? module.name,
    description: preamble?.attrs.description ?? null,
    preambleBody: preamble?.body ?? null,
    deps: module.deps,
    sections,
  }
}

const main = async (): Promise<void> => {
  const document = (await naplQ('.')) as CanonicalDocument
  const docModules = document.modules.filter((module) => totalDocsCount(module) > 0)

  if (docModules.length === 0) {
    process.stderr.write('generate-reference: zero modules carry docs fences, refusing to write an empty fixture\n')
    process.exitCode = 1
    return
  }

  const order = topoOrder(document.modules).filter((name) => docModules.some((module) => module.name === name))

  const modules: ReferenceModule[] = []
  for (const name of order) {
    const module = docModules.find((candidate) => candidate.name === name)
    if (module) modules.push(await buildModule(module))
  }

  const fixture: ReferenceFixture = {order, modules}

  await mkdir(dirname(outFile), {recursive: true})
  await writeFile(outFile, `${JSON.stringify(fixture, null, 2)}\n`)

  const sectionCount = modules.reduce((sum, module) => sum + module.sections.length, 0)
  const payloadCount = modules.reduce(
    (sum, module) => sum + module.sections.reduce((inner, section) => inner + section.docs.length, 0),
    0,
  )
  process.stdout.write(
    `generate-reference: wrote ${modules.length} module(s), ${sectionCount} section(s), ${payloadCount} docs payload(s)\n`,
  )
}

main().catch((error: unknown) => {
  process.stderr.write(`${error instanceof Error ? (error.stack ?? error.message) : String(error)}\n`)
  process.exitCode = 1
})
