import {spawnSync} from 'node:child_process'
import {mkdirSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {join, resolve} from 'node:path'
import {afterEach, beforeEach, describe, expect, it} from 'vitest'
import type {TraceStep} from '@napl-lang/editor/replay'
import {buildReplayGraph, eid, nid, trees} from '../helpers/replay-graph.ts'
import type {ReplayTraceDoc} from '../helpers/replay-build.ts'

const siteRoot = resolve(import.meta.dirname, '../..')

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
  return {code: proc.status ?? 1, output: `${proc.stdout ?? ''}${proc.stderr ?? ''}`}
}

describe('the tutorial build validates a replay trace against its checks', () => {
  let root: string

  beforeEach(() => {
    root = mkdtempSync(join(tmpdir(), 'replay-proof-'))
  })

  afterEach(() => {
    rmSync(root, {recursive: true, force: true})
  })

  it('accepts a canonical trace whose checks each pass at their declared step', () => {
    writeLesson(root, traceDoc(goodPlans()))
    const result = runBuild(root)
    expect(result.code, result.output).toBe(0)
  }, 180_000)

  it('fails the build when an invalidator does not break its check', () => {
    writeLesson(
      root,
      traceDoc([
        {checkId: 'flagged-then-clean', step: 3, invalidator: noopInvalidator},
        {checkId: 'reach-clean', step: 3, invalidator: editInvalidator},
      ]),
    )
    const result = runBuild(root)
    expect(result.code).toBe(1)
    expect(result.output).toContain('invalidator does not break')
  }, 180_000)

  it('fails the build when a check does not pass at its declared step', () => {
    writeLesson(
      root,
      traceDoc([
        {checkId: 'flagged-then-clean', step: 1, invalidator: editInvalidator},
        {checkId: 'reach-clean', step: 3, invalidator: editInvalidator},
      ]),
    )
    const result = runBuild(root)
    expect(result.code).toBe(1)
    expect(result.output).toContain('does not pass at step')
  }, 180_000)
})
