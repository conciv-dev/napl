import {spawnSync} from 'node:child_process'
import {mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {dirname, join, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'
import {afterEach, beforeEach, describe, expect, it} from 'vitest'

const here = dirname(fileURLToPath(import.meta.url))
const siteRoot = resolve(here, '..')

const LESSON_ID = 'justification-proof'

const STARTER_PROMPT = '---\nmodule: greeting\n---\nstarter\n'
const SOLUTION_PROMPT = '---\nmodule: greeting\n---\nhello world\n'

const lessonMdxWith = (checksYaml: string): string =>
  `---
title: Justification guard proof
description: Prove the build guards prompt-contains justifications.
id: ${LESSON_ID}
part: 99
partTitle: Synthetic proof
order: 1
objective: Prove the build guards prompt-contains justifications.
engine: none
files:
  - name: greeting.napl
    language: napl
checks:
${checksYaml}
---

Write a greeting that contains hello.
`

const writeLesson = (root: string, lessonText: string): void => {
  const lessonDir = join(root, 'content', LESSON_ID)
  mkdirSync(join(lessonDir, 'files'), {recursive: true})
  mkdirSync(join(lessonDir, 'solution'), {recursive: true})
  writeFileSync(join(lessonDir, 'lesson.mdx'), lessonText)
  writeFileSync(join(lessonDir, 'files/greeting.napl'), STARTER_PROMPT)
  writeFileSync(join(lessonDir, 'solution/greeting.napl'), SOLUTION_PROMPT)
}

interface BuildResult {
  code: number
  output: string
  fixturesDir: string
}

const runBuild = (root: string): BuildResult => {
  const out = join(root, 'out')
  const fixturesDir = join(out, 'fixtures')
  mkdirSync(fixturesDir, {recursive: true})
  const proc = spawnSync('node', ['--experimental-strip-types', 'scripts/build-tutorial.ts'], {
    cwd: siteRoot,
    encoding: 'utf8',
    env: {
      ...process.env,
      TUTORIAL_CONTENT_DIR: join(root, 'content'),
      TUTORIAL_FIXTURES_DIR: fixturesDir,
      TUTORIAL_INDEX_FILE: join(out, 'index.gen.ts'),
    },
  })
  return {code: proc.status ?? 1, output: `${proc.stdout ?? ''}${proc.stderr ?? ''}`, fixturesDir}
}

interface OutputCheck {
  kind: string
  id: string
  justification?: unknown
}

interface OutputLesson {
  checks: OutputCheck[]
}

const validCheck = `  - kind: prompt-contains
    id: contains-hello
    label: Prompt must contain hello
    pattern: hello
    justification: The greeting prompt must actually greet.`

const missingJustificationCheck = `  - kind: prompt-contains
    id: contains-hello
    label: Prompt must contain hello
    pattern: hello`

const nonStringJustificationCheck = `  - kind: prompt-contains
    id: contains-hello
    label: Prompt must contain hello
    pattern: hello
    justification: 123`

const laterMissingChecks = `  - kind: prompt-contains
    id: first-check
    label: First prompt check
    pattern: hello
    justification: The first reason.
  - kind: prompt-contains
    id: second-check
    label: Second prompt check
    pattern: world`

describe('build-tutorial prompt-contains justification guard', () => {
  let root: string

  beforeEach(() => {
    root = mkdtempSync(join(tmpdir(), 'justification-proof-'))
  })

  afterEach(() => {
    rmSync(root, {recursive: true, force: true})
  })

  it('builds a lesson whose prompt-contains check carries a justification and strips it from the generated fixture', () => {
    writeLesson(root, lessonMdxWith(validCheck))
    const result = runBuild(root)
    expect(result.code, result.output).toBe(0)

    const lesson = JSON.parse(readFileSync(join(result.fixturesDir, `${LESSON_ID}.json`), 'utf8')) as OutputLesson
    const promptChecks = lesson.checks.filter((check) => check.kind === 'prompt-contains')
    expect(promptChecks.length).toBeGreaterThan(0)
    for (const check of promptChecks) {
      expect(check).not.toHaveProperty('justification')
    }
  })

  it('fails the build when a prompt-contains check has no justification, naming the lesson and check', () => {
    writeLesson(root, lessonMdxWith(missingJustificationCheck))
    const result = runBuild(root)
    expect(result.code).toBe(1)
    expect(result.output).toContain(`lesson ${LESSON_ID}`)
    expect(result.output).toContain('"contains-hello"')
    expect(result.output).toContain('requires a justification')
  })

  it('fails the build when a prompt-contains justification is not a string', () => {
    writeLesson(root, lessonMdxWith(nonStringJustificationCheck))
    const result = runBuild(root)
    expect(result.code).toBe(1)
    expect(result.output).toContain(`lesson ${LESSON_ID}`)
    expect(result.output).toContain('"contains-hello"')
    expect(result.output).toContain('requires a justification')
  })

  it('examines every prompt-contains check, flagging a later one that is missing its justification', () => {
    writeLesson(root, lessonMdxWith(laterMissingChecks))
    const result = runBuild(root)
    expect(result.code).toBe(1)
    expect(result.output).toContain(`lesson ${LESSON_ID}`)
    expect(result.output).toContain('"second-check"')
    expect(result.output).not.toContain('"first-check"')
  })
})
