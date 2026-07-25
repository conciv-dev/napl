import {mkdir, readdir, readFile, rm, writeFile} from 'node:fs/promises'
import {dirname, join, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'
import {initNaplWasm, parseFrontmatterDiagnostics, type Diagnostic} from '@napl-lang/wasm'
import type {ReplayFixture, TutorialCheck} from '@napl-lang/editor'
import {parse as parseYaml} from 'yaml'
import {z} from 'zod'
import {makeReplayDerive, parseReplayTraceDoc, validateReplayLesson} from './replay-build.ts'
import {validateReplayFixtures} from './validate-replay-fixtures.ts'

const here = dirname(fileURLToPath(import.meta.url))
const siteRoot = resolve(here, '..')
const contentDir = process.env.TUTORIAL_CONTENT_DIR ?? join(siteRoot, 'content/tutorial')
const fixturesDir = process.env.TUTORIAL_FIXTURES_DIR ?? join(siteRoot, 'src/fixtures/tutorial')
const indexFile = process.env.TUTORIAL_INDEX_FILE ?? join(siteRoot, 'src/lib/tutorial-index.gen.ts')

const checkSchema = z.discriminatedUnion('kind', [
  z.object({
    kind: z.literal('no-diagnostic'),
    id: z.string(),
    label: z.string(),
    code: z.string().optional(),
    severity: z.enum(['error', 'warning', 'info']).optional(),
  }),
  z.object({
    kind: z.literal('has-diagnostic'),
    id: z.string(),
    label: z.string(),
    code: z.string(),
    severity: z.enum(['error', 'warning', 'info']).optional(),
  }),
  z.object({
    kind: z.literal('frontmatter-key'),
    id: z.string(),
    label: z.string(),
    key: z.string(),
    present: z.boolean().optional(),
    equals: z.string().optional(),
    contains: z.string().optional(),
  }),
  z.object({kind: z.literal('test-count'), id: z.string(), label: z.string(), min: z.number().int()}),
  z.object({
    kind: z.literal('prompt-contains'),
    id: z.string(),
    label: z.string(),
    pattern: z.string(),
    target: z.string().optional(),
    justification: z.string(),
  }),
  z.object({
    kind: z.literal('generation-ran'),
    id: z.string(),
    label: z.string(),
    engine: z.enum(['replay', 'live']).optional(),
  }),
  z.object({kind: z.literal('mapl-entry'), id: z.string(), label: z.string(), maplKind: z.string()}),
  z.object({kind: z.literal('edited-since-solve'), id: z.string(), label: z.string()}),
  z.object({kind: z.literal('replay-node'), id: z.string(), label: z.string(), nodeId: z.string()}),
  z.object({
    kind: z.literal('replay-sequence'),
    id: z.string(),
    label: z.string(),
    steps: z.array(z.array(z.string()).min(1)).min(1),
  }),
  z.object({
    kind: z.literal('attribution-selected'),
    id: z.string(),
    label: z.string(),
    generatedRangeId: z.string(),
    promptSentenceId: z.string(),
    genId: z.string(),
  }),
  z.object({
    kind: z.literal('workflow-action'),
    id: z.string(),
    label: z.string(),
    actionId: z.enum(['reconcile-amend', 'drift-discard']),
  }),
])

const manifestSchema = z.object({
  id: z.string().regex(/^[a-z0-9-]+$/),
  part: z.number().int().positive(),
  partTitle: z.string(),
  order: z.number().int().positive(),
  title: z.string(),
  objective: z.string(),
  engine: z.enum(['none', 'replay', 'live']),
  files: z.array(z.object({name: z.string(), language: z.enum(['napl', 'source', 'mapl'])})).min(1),
  checks: z.array(checkSchema),
  notes: z.string().optional(),
})

type Check = z.infer<typeof checkSchema>
type Manifest = z.infer<typeof manifestSchema>

interface BuildCheckState {
  diagnostics: Diagnostic[]
  frontmatter: Record<string, unknown> | null
  files: Record<string, string>
  promptName: string
  mapl: Array<{kind: string}>
  lastRun: {engine: 'replay' | 'live'; completed: boolean} | null
  editedSinceSolve: boolean
}

interface BuiltLesson {
  id: string
  dir: string
  slug: string[]
  part: number
  partTitle: string
  order: number
  title: string
  objective: string
  engine: 'none' | 'replay' | 'live'
  checks: TutorialCheck[]
  completeOnVisit: boolean
  files: Array<{name: string; language: 'napl' | 'source' | 'mapl'; content: string}>
  solution: Record<string, string>
  notes: string | null
  replay: {fixture: ReplayFixture} | null
}

interface BuiltEntry {
  dirName: string
  manifest: Manifest
  lesson: BuiltLesson
}

const DIAGNOSTIC_CODES: Record<string, RegExp> = {
  'frontmatter-invalid': /invalid YAML frontmatter/i,
  'frontmatter-missing': /missing YAML frontmatter/i,
  'module-empty': /module must not be empty/i,
  drift: /drift|changed since last gen/i,
}

const diagnosticMatches = (
  diagnostic: Diagnostic,
  code: string | undefined,
  severity: 'error' | 'warning' | 'info' | undefined,
): boolean => {
  if (severity && diagnostic.severity !== severity) return false
  if (!code) return true
  const known = DIAGNOSTIC_CODES[code]
  if (known) return known.test(diagnostic.message)
  return diagnostic.message.toLowerCase().includes(code.toLowerCase())
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value)

const parseFrontmatterBlock = (content: string): Record<string, unknown> | null => {
  const match = /^---\r?\n([\s\S]*?)\r?\n---/.exec(content)
  if (!match) return null
  try {
    const parsed: unknown = parseYaml(match[1] ?? '')
    return isRecord(parsed) ? parsed : null
  } catch {
    return null
  }
}

const promptFileName = (manifest: Manifest): string =>
  manifest.files.find((file) => file.language === 'napl')?.name ?? manifest.files[0]?.name ?? ''

const valueContains = (value: unknown, needle: string): boolean => {
  if (Array.isArray(value)) return value.some((item) => String(item) === needle)
  if (value === null || value === undefined) return false
  return String(value).includes(needle)
}

type CheckOf<K extends Check['kind']> = Extract<Check, {kind: K}>

const checkNoDiagnostic = (check: CheckOf<'no-diagnostic'>, state: BuildCheckState): boolean =>
  !state.diagnostics.some((diagnostic) => diagnosticMatches(diagnostic, check.code, check.severity))

const checkHasDiagnostic = (check: CheckOf<'has-diagnostic'>, state: BuildCheckState): boolean =>
  state.diagnostics.some((diagnostic) => diagnosticMatches(diagnostic, check.code, check.severity))

const checkFrontmatterKey = (check: CheckOf<'frontmatter-key'>, state: BuildCheckState): boolean => {
  const frontmatter = state.frontmatter
  if (!frontmatter || !Object.prototype.hasOwnProperty.call(frontmatter, check.key)) return false
  const value = frontmatter[check.key]
  if (check.equals !== undefined) return String(value) === check.equals
  if (check.contains !== undefined) return valueContains(value, check.contains)
  return value !== undefined && value !== null && value !== ''
}

const checkTestCount = (check: CheckOf<'test-count'>, state: BuildCheckState): boolean => {
  const tests = state.frontmatter?.tests
  return Array.isArray(tests) && tests.length >= check.min
}

const bodyOf = (content: string): string => content.replace(/^---\r?\n[\s\S]*?\r?\n---\r?\n?/, '')

const checkPromptContains = (check: CheckOf<'prompt-contains'>, state: BuildCheckState): boolean => {
  const content = check.target ? state.files[check.target] : state.files[state.promptName]
  if (content === undefined) return false
  try {
    return new RegExp(check.pattern).test(bodyOf(content))
  } catch {
    return false
  }
}

const checkGenerationRan = (check: CheckOf<'generation-ran'>, state: BuildCheckState): boolean =>
  state.lastRun !== null && state.lastRun.completed && (!check.engine || state.lastRun.engine === check.engine)

const checkMaplEntry = (check: CheckOf<'mapl-entry'>, state: BuildCheckState): boolean =>
  state.mapl.some((entry) => entry.kind === check.maplKind)

const evaluateCheck = (check: Check, state: BuildCheckState): boolean => {
  switch (check.kind) {
    case 'no-diagnostic':
      return checkNoDiagnostic(check, state)
    case 'has-diagnostic':
      return checkHasDiagnostic(check, state)
    case 'frontmatter-key':
      return checkFrontmatterKey(check, state)
    case 'test-count':
      return checkTestCount(check, state)
    case 'prompt-contains':
      return checkPromptContains(check, state)
    case 'generation-ran':
      return checkGenerationRan(check, state)
    case 'mapl-entry':
      return checkMaplEntry(check, state)
    case 'edited-since-solve':
      return state.editedSinceSolve
    case 'replay-node':
    case 'replay-sequence':
    case 'attribution-selected':
    case 'workflow-action':
      throw new Error(`replay check "${check.id}" cannot be evaluated statically; it belongs to a replay lesson`)
  }
}

const readDir = async (dir: string): Promise<Record<string, string>> => {
  const files: Record<string, string> = {}
  let entries
  try {
    entries = await readdir(dir, {withFileTypes: true})
  } catch {
    return files
  }
  for (const entry of entries) {
    if (entry.isFile()) {
      files[entry.name] = await readFile(join(dir, entry.name), 'utf8')
    }
  }
  return files
}

const stripJustification = (check: Check): TutorialCheck => {
  if (check.kind !== 'prompt-contains') return check
  return {kind: check.kind, id: check.id, label: check.label, pattern: check.pattern, target: check.target}
}

const buildLesson = async (dirName: string): Promise<BuiltEntry> => {
  const lessonDir = join(contentDir, dirName)
  const manifestRaw = await readFile(join(lessonDir, 'manifest.yaml'), 'utf8')
  const parsed = manifestSchema.safeParse(parseYaml(manifestRaw))
  if (!parsed.success) {
    throw new Error(`manifest ${dirName} is invalid:\n${JSON.stringify(z.treeifyError(parsed.error), null, 2)}`)
  }
  const manifest = parsed.data

  const startFiles = await readDir(join(lessonDir, 'files'))
  for (const file of manifest.files) {
    if (!(file.name in startFiles)) throw new Error(`lesson ${manifest.id}: files/${file.name} is missing`)
  }

  const replay = manifest.engine === 'replay' ? await buildReplayLesson(manifest, lessonDir) : null
  const solutionFiles = replay ? {} : await buildStaticSolution(manifest, lessonDir)

  return {
    dirName,
    manifest,
    lesson: {
      id: manifest.id,
      dir: dirName,
      slug: [dirName, 'lesson'],
      part: manifest.part,
      partTitle: manifest.partTitle,
      order: manifest.order,
      title: manifest.title,
      objective: manifest.objective,
      engine: manifest.engine,
      checks: manifest.checks.map(stripJustification),
      completeOnVisit: manifest.checks.length === 0,
      files: manifest.files.map((file) => ({
        name: file.name,
        language: file.language,
        content: startFiles[file.name] ?? '',
      })),
      solution: Object.fromEntries(manifest.files.map((file) => [file.name, solutionFiles[file.name] ?? ''])),
      notes: manifest.notes ?? null,
      replay: replay ? {fixture: replay} : null,
    },
  }
}

const buildStaticSolution = async (manifest: Manifest, lessonDir: string): Promise<Record<string, string>> => {
  const solutionFiles = await readDir(join(lessonDir, 'solution'))
  for (const file of manifest.files) {
    if (!(file.name in solutionFiles)) throw new Error(`lesson ${manifest.id}: solution/${file.name} is missing`)
  }
  const promptName = promptFileName(manifest)
  const promptContent = solutionFiles[promptName] ?? ''
  const state: BuildCheckState = {
    diagnostics: parseFrontmatterDiagnostics(promptContent),
    frontmatter: parseFrontmatterBlock(promptContent),
    files: solutionFiles,
    promptName,
    mapl: [],
    lastRun: manifest.engine === 'none' ? null : {engine: manifest.engine, completed: true},
    editedSinceSolve: true,
  }
  for (const check of manifest.checks) {
    if (!evaluateCheck(check, state)) {
      throw new Error(
        `lesson ${manifest.id}: solution FAILS its own check "${check.id}" (${check.kind}). ` +
          `The tutorial cannot ship a self-contradictory lesson.`,
      )
    }
  }
  return solutionFiles
}

const readReplayJson = async <T>(path: string): Promise<T> => {
  const raw = await readFile(path, 'utf8')
  return JSON.parse(raw) as T
}

const buildReplayLesson = async (manifest: Manifest, lessonDir: string): Promise<ReplayFixture> => {
  const where = `lesson ${manifest.id}`
  if (manifest.checks.length === 0) throw new Error(`${where}: a replay lesson must declare at least one check`)
  const fixturePath = join(lessonDir, 'replay/fixture.json')
  const tracePath = join(lessonDir, 'replay/trace.json')
  const fixture = await readReplayJson<ReplayFixture>(fixturePath)
  const traceDoc = parseReplayTraceDoc(await readReplayJson<unknown>(tracePath), `${where}: replay/trace.json`)
  const checks = manifest.checks.map(stripJustification)
  const derive = makeReplayDerive((content) => parseFrontmatterDiagnostics(content))
  validateReplayLesson({fixture, checks, traceDoc}, derive, where)
  return fixture
}

const renderIndex = (lessons: BuiltEntry[]): string => {
  const meta = lessons.map((entry) => ({
    id: entry.lesson.id,
    dir: entry.lesson.dir,
    slug: entry.lesson.slug,
    part: entry.lesson.part,
    partTitle: entry.lesson.partTitle,
    order: entry.lesson.order,
    title: entry.lesson.title,
    objective: entry.lesson.objective,
    engine: entry.lesson.engine,
    checkCount: entry.lesson.checks.length,
    completeOnVisit: entry.lesson.completeOnVisit,
  }))

  const parts: Array<{part: number; title: string; lessonIds: string[]}> = []
  for (const entry of meta) {
    let part = parts.find((candidate) => candidate.part === entry.part)
    if (!part) {
      part = {part: entry.part, title: entry.partTitle, lessonIds: []}
      parts.push(part)
    }
    part.lessonIds.push(entry.id)
  }

  return `export interface TutorialLessonMeta {
  id: string
  dir: string
  slug: string[]
  part: number
  partTitle: string
  order: number
  title: string
  objective: string
  engine: 'none' | 'replay' | 'live'
  checkCount: number
  completeOnVisit: boolean
}

export interface TutorialPart {
  part: number
  title: string
  lessonIds: string[]
}

export const tutorialLessons: TutorialLessonMeta[] = ${JSON.stringify(meta, null, 2)}

export const tutorialParts: TutorialPart[] = ${JSON.stringify(parts, null, 2)}

export const firstLessonId = ${JSON.stringify(meta[0]?.id ?? '')}

export const lessonById = (id: string): TutorialLessonMeta | undefined =>
  tutorialLessons.find((lesson) => lesson.id === id)
`
}

const run = async (): Promise<void> => {
  await initNaplWasm()

  const entries = await readdir(contentDir, {withFileTypes: true})
  const dirNames = entries
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .toSorted((a, b) => a.localeCompare(b))

  const lessons: BuiltEntry[] = []
  for (const dirName of dirNames) {
    lessons.push(await buildLesson(dirName))
  }

  lessons.sort((a, b) => {
    if (a.manifest.part !== b.manifest.part) return a.manifest.part - b.manifest.part
    return a.manifest.order - b.manifest.order
  })

  const ids = new Set<string>()
  for (const entry of lessons) {
    if (ids.has(entry.lesson.id)) throw new Error(`duplicate lesson id: ${entry.lesson.id}`)
    ids.add(entry.lesson.id)
  }

  await rm(fixturesDir, {recursive: true, force: true})
  await mkdir(fixturesDir, {recursive: true})

  for (const entry of lessons) {
    await writeFile(join(fixturesDir, `${entry.lesson.id}.json`), `${JSON.stringify(entry.lesson, null, 2)}\n`)
  }

  await writeFile(indexFile, renderIndex(lessons))

  const fixtureReport = await validateReplayFixtures()
  if (!fixtureReport.ok) {
    throw new Error(`${fixtureReport.summary}\n${fixtureReport.failures.join('\n')}`)
  }
  process.stdout.write(`built ${lessons.length} tutorial lessons; every solution passed its own checks\n`)
  process.stdout.write(`${fixtureReport.summary}\n`)
}

run().catch((error: unknown) => {
  process.stderr.write(`${error instanceof Error ? error.stack : String(error)}\n`)
  process.exitCode = 1
})
