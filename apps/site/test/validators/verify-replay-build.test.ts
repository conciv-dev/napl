import {beforeAll, describe, expect, it} from 'vitest'
import type {DeriveFn, TraceStep, TutorialCheck} from '@napl-lang/editor/replay'
import {buildReplayGraph, eid, nid, trees} from '../helpers/replay-graph.ts'
import {makeReplayDerive, validateReplayLesson, type ReplayTraceDoc} from '../helpers/replay-build.ts'

const FIXED_PROMPT = trees.fixed['greeting.napl'] as string

const GEN_TS: TraceStep = {kind: 'command', commandId: 'gen', args: {target: 'typescript'}}
const editInvalidator: TraceStep = {kind: 'mutate', files: {'greeting.napl': `${FIXED_PROMPT}\nedited by hand\n`}}
const noopInvalidator: TraceStep = {kind: 'mutate', files: {}}

const canonicalTrace = (): TraceStep[] => [GEN_TS, {kind: 'mutate', files: {'greeting.napl': FIXED_PROMPT}}, GEN_TS]

const checks: TutorialCheck[] = [
  {
    kind: 'replay-sequence',
    id: 'flagged-then-clean',
    label: 'Run the flagged gen then the clean gen',
    steps: [[eid('flagged')], [eid('clean')]],
  },
  {
    kind: 'replay-node',
    id: 'reach-clean',
    label: 'Reach the clean generated state',
    nodeId: nid('clean'),
  },
]

const traceDoc = (checkPlans: ReplayTraceDoc['checkPlans']): ReplayTraceDoc => ({
  trace: {steps: canonicalTrace()},
  checkPlans,
})

const goodPlans = (): ReplayTraceDoc['checkPlans'] => [
  {checkId: 'flagged-then-clean', step: 3, invalidator: editInvalidator},
  {checkId: 'reach-clean', step: 3, invalidator: editInvalidator},
]

const validate = (doc: ReplayTraceDoc, derive: DeriveFn): void => {
  validateReplayLesson({fixture: buildReplayGraph(), checks, traceDoc: doc}, derive, 'lesson replay-proof')
}

describe('validateReplayLesson enforces a replay trace against its checks', () => {
  let derive: DeriveFn

  beforeAll(async () => {
    const wasm = await import('@napl-lang/wasm')
    await wasm.initNaplWasm()
    derive = makeReplayDerive((content) => wasm.parseFrontmatterDiagnostics(content))
  })

  it('accepts a canonical trace whose checks each pass at their declared step', () => {
    expect(() => validate(traceDoc(goodPlans()), derive)).not.toThrow()
  })

  it('rejects the lesson when an invalidator does not break its check', () => {
    const doc = traceDoc([
      {checkId: 'flagged-then-clean', step: 3, invalidator: noopInvalidator},
      {checkId: 'reach-clean', step: 3, invalidator: editInvalidator},
    ])
    expect(() => validate(doc, derive)).toThrow(/invalidator does not break/)
  })

  it('rejects the lesson when a check does not pass at its declared step', () => {
    const doc = traceDoc([
      {checkId: 'flagged-then-clean', step: 1, invalidator: editInvalidator},
      {checkId: 'reach-clean', step: 3, invalidator: editInvalidator},
    ])
    expect(() => validate(doc, derive)).toThrow(/does not pass at step/)
  })
})
