import {readFileSync, readdirSync} from 'node:fs'
import {join, resolve} from 'node:path'
import {beforeAll, describe, expect, it} from 'vitest'
import {frontmatter} from 'fumadocs-core/content/md/frontmatter'
import {parse as parseYaml} from 'yaml'
import {allPass, runChecks, type CheckInput, type TutorialCheck} from '@napl-lang/editor'
import {lessonFrontmatterSchema} from '../../src/lib/tutorial-schema.ts'

const contentDir = resolve(import.meta.dirname, '../../content/tutorial')

interface LessonManifest {
  id: string
  engine: 'none' | 'replay' | 'live'
  files: {name: string; language: 'napl' | 'source' | 'mapl'}[]
  checks: TutorialCheck[]
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value)

const parseFrontmatterBlock = (content: string): Record<string, unknown> | null => {
  const match = /^---\r?\n([\s\S]*?)\r?\n---/.exec(content)
  if (!match) return null
  const parsed: unknown = parseYaml(match[1] ?? '')
  return isRecord(parsed) ? parsed : null
}

const displayNameOf = (fileName: string): string => {
  const stripped = fileName.slice(0, -4)
  return fileName.endsWith('.txt') && stripped.endsWith('.napl') ? stripped : fileName
}

const readNamedDir = (dir: string): Record<string, string> => {
  const files: Record<string, string> = {}
  for (const entry of readdirSync(dir, {withFileTypes: true})) {
    if (entry.isFile()) files[displayNameOf(entry.name)] = readFileSync(join(dir, entry.name), 'utf8')
  }
  return files
}

const lessonDirs = (): string[] =>
  readdirSync(contentDir, {withFileTypes: true})
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .toSorted((a, b) => a.localeCompare(b))

const manifestOf = (dir: string): LessonManifest => {
  const source = readFileSync(join(contentDir, dir, 'lesson.mdx'), 'utf8')
  return lessonFrontmatterSchema.parse(frontmatter(source).data) as unknown as LessonManifest
}

const promptNameOf = (manifest: LessonManifest): string =>
  manifest.files.find((file) => file.language === 'napl')?.name ?? manifest.files[0]?.name ?? ''

const RUNTIME_ONLY: ReadonlySet<string> = new Set([
  'generation-ran',
  'mapl-entry',
  'replay-node',
  'replay-sequence',
  'attribution-selected',
  'workflow-action',
])

describe('every tutorial solution passes its own static checks', () => {
  let diagnose: (content: string) => CheckInput['diagnostics']

  beforeAll(async () => {
    const wasm = await import('@napl-lang/wasm')
    await wasm.initNaplWasm()
    diagnose = (content) => wasm.parseFrontmatterDiagnostics(content)
  })

  for (const dir of lessonDirs()) {
    it(`the ${dir} solution satisfies the checks the lesson ships`, () => {
      const manifest = manifestOf(dir)

      if (manifest.engine === 'replay') {
        expect(
          manifest.checks.every((check) => RUNTIME_ONLY.has(check.kind)),
          `replay lesson ${manifest.id} must declare only replay checks; those are gated by the replay-trace validator`,
        ).toBe(true)
        return
      }

      const staticChecks = manifest.checks.filter((check) => !RUNTIME_ONLY.has(check.kind))
      expect(
        staticChecks.length,
        `lesson ${manifest.id} declares a runtime-only check the static gate cannot run`,
      ).toBe(manifest.checks.length)

      const solution = readNamedDir(join(contentDir, dir, 'solution'))
      const promptContent = solution[promptNameOf(manifest)] ?? ''
      const input: CheckInput = {
        files: solution,
        diagnostics: diagnose(promptContent),
        frontmatter: parseFrontmatterBlock(promptContent),
        mapl: [],
        lastRun: manifest.engine === 'none' ? null : {engine: manifest.engine, completed: true},
        editedSinceSolve: true,
      }

      const results = runChecks(manifest.checks, input)
      const failing = results.filter((result) => !result.pass).map((result) => result.id)
      expect(allPass(results), `lesson ${manifest.id} solution fails checks: ${failing.join(', ')}`).toBe(true)
    })
  }
})
