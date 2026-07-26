import {existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {join, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'
import {beforeAll, describe, expect, it} from 'vitest'
import {parse as parseYaml, stringify as stringifyYaml} from 'yaml'
import {z} from 'zod'
import {
  tutorialCheckSchema,
  type DeriveFn,
  type ReplayFixture,
  type TraceStep,
  type TutorialCheck,
} from '@napl-lang/editor/replay'
import {buildReplayGraph, previewChecks, trees} from '../helpers/replay-graph.ts'
import {
  makeReplayDerive,
  parseReplayTraceDoc,
  validateReplayLesson,
  type ReplayTraceDoc,
} from '../helpers/replay-build.ts'

const siteRoot = resolve(fileURLToPath(import.meta.url), '../../..')
const realContentDir = join(siteRoot, 'content/tutorial')

interface ReplayLessonScan {
  dir: string
  where: string
  checks: TutorialCheck[]
  fixture: ReplayFixture
  traceDoc: ReplayTraceDoc
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value)

const frontmatterOf = (content: string): Record<string, unknown> | null => {
  const match = /^---\r?\n([\s\S]*?)\r?\n---/.exec(content)
  if (!match) return null
  const parsed: unknown = parseYaml(match[1] ?? '')
  return isRecord(parsed) ? parsed : null
}

const extractFixture = (raw: unknown): ReplayFixture => {
  if (isRecord(raw) && isRecord(raw.fixture) && Array.isArray(raw.fixture.edges)) {
    return raw.fixture as unknown as ReplayFixture
  }
  return raw as ReplayFixture
}

const scanReplayLessons = (contentDir: string): ReplayLessonScan[] => {
  let entries
  try {
    entries = readdirSync(contentDir, {withFileTypes: true})
  } catch {
    return []
  }
  const scanned: ReplayLessonScan[] = []
  for (const entry of entries) {
    if (!entry.isDirectory()) continue
    const dir = entry.name
    const lessonPath = join(contentDir, dir, 'lesson.mdx')
    if (!existsSync(lessonPath)) continue
    const frontmatter = frontmatterOf(readFileSync(lessonPath, 'utf8'))
    if (!frontmatter || frontmatter.engine !== 'replay') continue
    const where = `tutorial/${dir}`
    const checks = z.array(tutorialCheckSchema).parse(frontmatter.checks ?? [])
    const fixture = extractFixture(JSON.parse(readFileSync(join(contentDir, dir, 'replay/fixture.json'), 'utf8')))
    const traceDoc = parseReplayTraceDoc(
      JSON.parse(readFileSync(join(contentDir, dir, 'replay/trace.json'), 'utf8')),
      where,
    )
    scanned.push({dir, where, checks, fixture, traceDoc})
  }
  return scanned
}

const FIXED_PROMPT = trees.fixed['greeting.napl'] as string
const GEN_TS: TraceStep = {kind: 'command', commandId: 'gen', args: {target: 'typescript'}}
const editInvalidator: TraceStep = {kind: 'mutate', files: {'greeting.napl': `${FIXED_PROMPT}\nedited by hand\n`}}

const minimalTraceDoc = (): ReplayTraceDoc => ({
  trace: {steps: [GEN_TS, {kind: 'mutate', files: {'greeting.napl': FIXED_PROMPT}}, GEN_TS]},
  checkPlans: [
    {checkId: 'flagged-then-clean', step: 3, invalidator: editInvalidator},
    {checkId: 'reach-clean', step: 3, invalidator: editInvalidator},
  ],
})

const writeMinimalReplayLesson = (root: string): void => {
  const dir = join(root, 'demo-replay')
  mkdirSync(join(dir, 'replay'), {recursive: true})
  const frontmatter = {
    title: 'Replay demo',
    description: 'A self-contained replay lesson for the non-vacuity guard.',
    id: 'demo-replay',
    part: 1,
    partTitle: 'Demo',
    order: 1,
    objective: 'Prove the replay scanner finds and validates a replay lesson.',
    engine: 'replay',
    files: [{name: 'greeting.napl', language: 'napl'}],
    checks: previewChecks(),
  }
  writeFileSync(join(dir, 'lesson.mdx'), `---\n${stringifyYaml(frontmatter)}---\n\nA minimal replay lesson.\n`)
  writeFileSync(join(dir, 'replay/fixture.json'), JSON.stringify(buildReplayGraph(), null, 2))
  writeFileSync(join(dir, 'replay/trace.json'), JSON.stringify(minimalTraceDoc(), null, 2))
}

const runLesson = (lesson: ReplayLessonScan, derive: DeriveFn): void => {
  validateReplayLesson(
    {fixture: lesson.fixture, checks: lesson.checks, traceDoc: lesson.traceDoc},
    derive,
    lesson.where,
  )
}

describe('every engine:replay tutorial lesson validates against its recorded trace', () => {
  let derive: DeriveFn

  beforeAll(async () => {
    const wasm = await import('@napl-lang/wasm')
    await wasm.initNaplWasm()
    derive = makeReplayDerive((content) => wasm.parseFrontmatterDiagnostics(content))
  })

  it('runs validateReplayLesson against the parsed checks, fixture, and trace of every replay lesson on disk', () => {
    const lessons = scanReplayLessons(realContentDir)
    expect(lessons.length).toBeGreaterThanOrEqual(0)
    for (const lesson of lessons) {
      expect(() => runLesson(lesson, derive), `${lesson.where} must validate against its recorded trace`).not.toThrow()
    }
  })

  it('the scanner finds and validates a replay lesson when one exists', () => {
    const tempRoot = mkdtempSync(join(tmpdir(), 'replay-lesson-scan-'))
    try {
      writeMinimalReplayLesson(tempRoot)
      const lessons = scanReplayLessons(tempRoot)
      expect(lessons).toHaveLength(1)
      const only = lessons[0]
      if (!only) throw new Error('scanner failed to find the seeded replay lesson')
      expect(only.checks.map((check) => check.id)).toEqual(['flagged-then-clean', 'reach-clean'])
      expect(() => runLesson(only, derive)).not.toThrow()
    } finally {
      rmSync(tempRoot, {recursive: true, force: true})
    }
  })
})
