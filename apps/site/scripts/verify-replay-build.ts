import {spawnSync} from 'node:child_process'
import {mkdirSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {dirname, join, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'
import type {TraceStep} from '@napl-lang/editor/replay'
import {buildReplayGraph, eid, nid, trees} from './replay-graph.ts'
import type {ReplayTraceDoc} from './replay-build.ts'

const here = dirname(fileURLToPath(import.meta.url))
const siteRoot = resolve(here, '..')

const FIXED_PROMPT = trees.fixed['greeting.napl'] as string

const GEN_TS: TraceStep = {kind: 'command', commandId: 'gen', args: {target: 'typescript'}}
const editInvalidator: TraceStep = {kind: 'mutate', files: {'greeting.napl': `${FIXED_PROMPT}\nedited by hand\n`}}
const noopInvalidator: TraceStep = {kind: 'mutate', files: {}}

const canonicalTrace = (): TraceStep[] => [GEN_TS, {kind: 'mutate', files: {'greeting.napl': FIXED_PROMPT}}, GEN_TS]

const lessonMdx = `---
title: Synthetic replay proof
description: Prove the build validates a replay trace.
id: replay-proof
part: 99
partTitle: Synthetic proof
order: 1
objective: Prove the build validates a replay trace.
engine: replay
files:
  - name: greeting.napl
    language: napl
checks:
  - kind: replay-sequence
    id: flagged-then-clean
    label: Run the flagged gen then the clean gen
    steps:
      - ['${eid('flagged')}']
      - ['${eid('clean')}']
  - kind: replay-node
    id: reach-clean
    label: Reach the clean generated state
    nodeId: ${nid('clean')}
---

Run the flagged generation, then the clean one.
`

const traceDoc = (checkPlans: ReplayTraceDoc['checkPlans']): ReplayTraceDoc => ({
  trace: {steps: canonicalTrace()},
  checkPlans,
})

const goodPlans = (): ReplayTraceDoc['checkPlans'] => [
  {checkId: 'flagged-then-clean', step: 3, invalidator: editInvalidator},
  {checkId: 'reach-clean', step: 3, invalidator: editInvalidator},
]

const writeLesson = (root: string, doc: ReplayTraceDoc): void => {
  const lessonDir = join(root, 'content/replay-proof')
  mkdirSync(join(lessonDir, 'files'), {recursive: true})
  mkdirSync(join(lessonDir, 'replay'), {recursive: true})
  writeFileSync(join(lessonDir, 'lesson.mdx'), lessonMdx)
  writeFileSync(join(lessonDir, 'files/greeting.napl'), trees.start['greeting.napl'] as string)
  writeFileSync(join(lessonDir, 'replay/fixture.json'), `${JSON.stringify(buildReplayGraph(), null, 2)}\n`)
  writeFileSync(join(lessonDir, 'replay/trace.json'), `${JSON.stringify(doc, null, 2)}\n`)
}

const runBuild = (root: string): {code: number; output: string} => {
  const out = join(root, 'out')
  mkdirSync(out, {recursive: true})
  const proc = spawnSync('node', ['--experimental-strip-types', 'scripts/build-tutorial.ts'], {
    cwd: siteRoot,
    encoding: 'utf8',
    env: {
      ...process.env,
      TUTORIAL_CONTENT_DIR: join(root, 'content'),
      TUTORIAL_FIXTURES_DIR: join(out, 'fixtures'),
      TUTORIAL_INDEX_FILE: join(out, 'index.gen.ts'),
    },
  })
  return {code: proc.status ?? 1, output: `${proc.stdout}${proc.stderr}`}
}

interface Case {
  name: string
  doc: ReplayTraceDoc
  expectCode: number
  expectContains?: string
}

const cases: Case[] = [
  {name: 'canonical trace passes every check at its step', doc: traceDoc(goodPlans()), expectCode: 0},
  {
    name: 'an invalidator that does not break its check fails the build',
    doc: traceDoc([
      {checkId: 'flagged-then-clean', step: 3, invalidator: noopInvalidator},
      {checkId: 'reach-clean', step: 3, invalidator: editInvalidator},
    ]),
    expectCode: 1,
    expectContains: 'invalidator does not break',
  },
  {
    name: 'a check that does not pass at its declared step fails the build',
    doc: traceDoc([
      {checkId: 'flagged-then-clean', step: 1, invalidator: editInvalidator},
      {checkId: 'reach-clean', step: 3, invalidator: editInvalidator},
    ]),
    expectCode: 1,
    expectContains: 'does not pass at step',
  },
]

const run = (): void => {
  const failures: string[] = []
  for (const testCase of cases) {
    const root = mkdtempSync(join(tmpdir(), 'replay-proof-'))
    try {
      writeLesson(root, testCase.doc)
      const result = runBuild(root)
      const codeOk = result.code === testCase.expectCode
      const textOk = testCase.expectContains === undefined || result.output.includes(testCase.expectContains)
      if (codeOk && textOk) {
        process.stdout.write(`ok: ${testCase.name}\n`)
      } else {
        failures.push(
          `${testCase.name}: expected code ${testCase.expectCode}` +
            `${testCase.expectContains ? ` and text "${testCase.expectContains}"` : ''}, ` +
            `got code ${result.code}\n${result.output}`,
        )
      }
    } finally {
      rmSync(root, {recursive: true, force: true})
    }
  }
  if (failures.length > 0) {
    for (const failure of failures) process.stderr.write(`FAIL: ${failure}\n`)
    process.exit(1)
  }
  process.stdout.write(`replay build integration proven: ${cases.length} synthetic cases passed\n`)
}

run()
