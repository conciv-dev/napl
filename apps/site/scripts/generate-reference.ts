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
const WHOLE_FILE_PREVIEW_LINES = 40
export const REGEN_COMMAND = 'node --experimental-strip-types apps/site/scripts/generate-reference.ts'

export interface DocsPayload {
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
  head?: string
}

export interface DocumentSection {
  module: string
  lines: [number, number]
  docs: DocsPayload[]
  files: DocumentFileRef[]
  cases: Array<{name: string}>
  referenceStatus?: string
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
  mergedSectionCount: number
}

interface ReferenceFixture {
  gitSha: string
  order: string[]
  modules: ReferenceModule[]
}

const naplQ = async (expr: string): Promise<unknown> => {
  const {stdout} = await run(naplBin, ['q', expr], {
    cwd: repoRoot,
    maxBuffer: 64 * 1024 * 1024,
  })
  return JSON.parse(stdout)
}

const naplPromptBytes = async (path: string, lines: [number, number], head: string): Promise<string> =>
  runWithStdin(naplBin, ['prompt', '--bytes'], repoRoot, `${JSON.stringify({path, lines, head})}\n`)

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

export interface MergedSection {
  lines: [number, number]
  docs: DocsPayload[]
  files: DocumentFileRef[]
  cases: Array<{name: string}>
  stale: boolean
}

const docsKey = (docs: DocsPayload): string => `${docs.directive}:${docs.lines[0]}-${docs.lines[1]}`
const fileKey = (file: DocumentFileRef): string =>
  `${file.path ?? file.promptPath ?? ''}:${file.claim}:${file.lines ? file.lines.join('-') : 'whole'}`

export const regroupSections = (sections: DocumentSection[]): MergedSection[] => {
  const order: string[] = []
  const byKey = new Map<string, MergedSection>()
  for (const section of sections) {
    const key = `${section.lines[0]}-${section.lines[1]}`
    let merged = byKey.get(key)
    if (!merged) {
      merged = {lines: section.lines, docs: [], files: [], cases: [], stale: false}
      byKey.set(key, merged)
      order.push(key)
    }
    const seenDocs = new Set(merged.docs.map(docsKey))
    for (const doc of section.docs) {
      if (seenDocs.has(docsKey(doc))) continue
      seenDocs.add(docsKey(doc))
      merged.docs.push(doc)
    }
    const seenFiles = new Set(merged.files.map(fileKey))
    for (const file of section.files) {
      if (seenFiles.has(fileKey(file))) continue
      seenFiles.add(fileKey(file))
      merged.files.push(file)
    }
    const seenCases = new Set(merged.cases.map((c) => c.name))
    for (const c of section.cases) {
      if (seenCases.has(c.name)) continue
      seenCases.add(c.name)
      merged.cases.push(c)
    }
    if (section.referenceStatus && section.referenceStatus !== 'fresh') merged.stale = true
  }
  return order.map((key) => {
    const merged = byKey.get(key)
    if (!merged) throw new Error(`regroupSections: missing key ${key}`)

    merged.files = [...merged.files].toSorted((a, b) => {
      const lenA = a.lines ? a.lines[1] - a.lines[0] : Number.POSITIVE_INFINITY
      const lenB = b.lines ? b.lines[1] - b.lines[0] : Number.POSITIVE_INFINITY
      if (lenA !== lenB) return lenA - lenB
      const pathA = a.path ?? a.promptPath ?? ''
      const pathB = b.path ?? b.promptPath ?? ''
      if (pathA !== pathB) return pathA < pathB ? -1 : 1
      const startA = a.lines ? a.lines[0] : 0
      const startB = b.lines ? b.lines[0] : 0
      return startA - startB
    })
    return merged
  })
}

export const joinContainedCases = (merged: MergedSection[]): MergedSection[] => {
  const docsGroups = merged.filter((group) => group.docs.length > 0)
  for (const caseOnly of merged) {
    if (caseOnly.docs.length > 0) continue
    if (caseOnly.cases.length === 0) continue
    let best: MergedSection | null = null
    for (const group of docsGroups) {
      const contains = group.lines[0] <= caseOnly.lines[0] && caseOnly.lines[1] <= group.lines[1]
      if (!contains) continue
      const bestSpan = best ? best.lines[1] - best.lines[0] : Number.POSITIVE_INFINITY
      const groupSpan = group.lines[1] - group.lines[0]
      if (groupSpan < bestSpan) best = group
    }
    if (!best) continue
    const seenCases = new Set(best.cases.map((c) => c.name))
    for (const c of caseOnly.cases) {
      if (seenCases.has(c.name)) continue
      seenCases.add(c.name)
      best.cases.push(c)
    }
    const seenFiles = new Set(best.files.map(fileKey))
    for (const file of caseOnly.files) {
      if (seenFiles.has(fileKey(file))) continue
      seenFiles.add(fileKey(file))
      best.files.push(file)
    }
    if (caseOnly.stale) best.stale = true
  }
  return merged
}

const buildFileRefs = async (files: DocumentFileRef[], context: string): Promise<ReferenceFileRef[]> => {
  const out: ReferenceFileRef[] = []
  for (const file of files) {
    const path = file.path ?? file.promptPath
    if (!path) continue
    const blobHead = file.head
    if (!blobHead) {
      throw new Error(`${context}: ${path} carries no blob head, cannot read committed bytes`)
    }
    if (file.claim === 'whole' || !file.lines) {
      try {
        const headLines: [number, number] = [1, WHOLE_FILE_PREVIEW_LINES]
        const preview = await naplPromptBytes(path, headLines, blobHead)
        out.push({
          path,
          claim: 'whole',
          lines: null,
          code: preview,
          truncated: true,
          truncatedAtLine: WHOLE_FILE_PREVIEW_LINES,
        })
      } catch (error) {
        const detail = error instanceof Error ? error.message : String(error)
        throw new Error(`${context}: failed to retrieve head of ${path}: ${detail}`, {cause: error})
      }
      continue
    }
    try {
      const code = await naplPromptBytes(path, file.lines, blobHead)
      out.push({path, claim: 'range', lines: file.lines, code, truncated: false, truncatedAtLine: null})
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
  const sections: ReferenceSection[] = []
  const merged = joinContainedCases(regroupSections(module.sections))
  const seenPayloadKeys = new Set<string>()
  for (const group of merged) {
    if (group.docs.length === 0) continue
    for (const doc of group.docs) {
      const key = docsKey(doc)
      if (seenPayloadKeys.has(key)) {
        throw new Error(
          `module "${module.name}": docs payload ${key} is claimed by more than one rendered section after regrouping`,
        )
      }
      seenPayloadKeys.add(key)
    }
    const rawHeading = headingFor(module.outline, group.lines[0])
    const heading = rawHeading
      ? {text: rawHeading.text, level: rawHeading.level, id: slugger.slug(rawHeading.text)}
      : null
    const context = `module "${module.name}", section "${heading?.text ?? `lines ${group.lines[0]}-${group.lines[1]}`}"`
    sections.push({
      id: `${module.name}-${group.lines[0]}-${group.lines[1]}`,
      heading,
      lines: group.lines,
      docs: group.docs,
      guarantees: group.cases.map((c) => ({
        name: c.name,
        id: slugger.slug(`${heading?.id ?? module.name}-${c.name}`),
      })),
      files: await buildFileRefs(group.files, context),
      stale: group.stale,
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
    sections,
    mergedSectionCount: merged.length,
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

const isCommitReachable = async (sha: string): Promise<boolean> => {
  try {
    await run('git', ['cat-file', '-e', `${sha}^{commit}`], {cwd: repoRoot})
    return true
  } catch {
    return false
  }
}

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
  const pinnedSha = /"gitSha": "([^"]*)"/.exec(committed)?.[1] ?? null
  if (!pinnedSha || !(await isCommitReachable(pinnedSha))) {
    process.stderr.write(
      `generate-reference --check: pinned gitSha ${pinnedSha ?? '(missing)'} is not a commit reachable in this repo\n`,
    )
    process.exitCode = 1
    return
  }
  const freshWithoutSha = fresh.replace(/"gitSha": "[^"]*"/, '"gitSha": "<pinned>"')
  const committedWithoutSha = committed.replace(/"gitSha": "[^"]*"/, '"gitSha": "<pinned>"')
  if (freshWithoutSha === committedWithoutSha) {
    process.stdout.write(`generate-reference --check: fixture is up to date (pinned gitSha ${pinnedSha})\n`)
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
  const mergedCount = fixture.modules.reduce((sum, module) => sum + module.mergedSectionCount, 0)
  const payloadCount = fixture.modules.reduce(
    (sum, module) => sum + module.sections.reduce((inner, section) => inner + section.docs.length, 0),
    0,
  )
  process.stdout.write(
    `generate-reference: wrote ${fixture.modules.length} module(s), ${sectionCount} rendered section(s) ` +
      `(${mergedCount} merged committed group(s)), ${payloadCount} docs payload(s)\n`,
  )
}

const main = async (): Promise<void> => {
  if (process.argv.includes('--check')) {
    await runCheck()
    return
  }
  await runWrite()
}

if (fileURLToPath(import.meta.url) === resolve(process.argv[1] ?? '')) {
  main().catch((error: unknown) => {
    process.stderr.write(`${error instanceof Error ? (error.stack ?? error.message) : String(error)}\n`)
    process.exitCode = 1
  })
}
