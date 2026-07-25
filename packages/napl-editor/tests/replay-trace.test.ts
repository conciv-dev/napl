import {describe, expect, it} from 'vitest'
import {
  runTraceValidation,
  type CanonicalTrace,
  type CheckTraceSpec,
  type DeriveFn,
  type TutorialCheck,
} from '../src/index.ts'
import {buildSyntheticFixture, edgeId, nid, PROMPT_FIXED} from './synthetic-fixture.ts'

const TS = {target: 'typescript'} as const

const derive: DeriveFn = () => ({diagnostics: [], frontmatter: null, mapl: []})

const trace: CanonicalTrace = {
  steps: [
    {kind: 'command', commandId: 'gen', args: TS},
    {kind: 'mutate', files: {'greeting.napl': PROMPT_FIXED}},
    {kind: 'command', commandId: 'gen', args: TS},
  ],
}

const sequenceCheck: TutorialCheck = {
  kind: 'replay-sequence',
  id: 'seq',
  label: 'Flagged then clean',
  steps: [[edgeId('flagged')], [edgeId('clean')]],
}

const nodeCheck: TutorialCheck = {kind: 'replay-node', id: 'clean', label: 'Clean holds', nodeId: nid('clean')}

describe('trace-based build validation', () => {
  it('passes each check at its step and proves each invalidator breaks it', () => {
    const specs: CheckTraceSpec[] = [
      {
        check: sequenceCheck,
        step: 3,
        invalidator: {kind: 'mutate', files: {'greeting.napl': 'learner keeps typing\n'}},
      },
      {check: nodeCheck, step: 3, invalidator: {kind: 'mutate', files: {'src/greeting.ts': '// broke it\n'}}},
    ]
    const report = runTraceValidation(buildSyntheticFixture(), trace, specs, derive)
    expect(report.unmatchedCommands).toEqual([])
    expect(report.ok).toBe(true)
    for (const entry of report.reports) {
      expect(entry.passedAtStep).toBe(true)
      expect(entry.failedAfterInvalidator).toBe(true)
    }
  })

  it('flags a canonical trace whose command does not match a recorded edge', () => {
    const brokenTrace: CanonicalTrace = {
      steps: [
        {kind: 'mutate', files: {'greeting.napl': 'never recorded\n'}},
        {kind: 'command', commandId: 'gen', args: TS},
      ],
    }
    const report = runTraceValidation(buildSyntheticFixture(), brokenTrace, [], derive)
    expect(report.ok).toBe(false)
    expect(report.unmatchedCommands.length).toBe(1)
  })

  it('flags an invalidator that fails to break its check', () => {
    const specs: CheckTraceSpec[] = [{check: nodeCheck, step: 3, invalidator: {kind: 'select', selection: null}}]
    const report = runTraceValidation(buildSyntheticFixture(), trace, specs, derive)
    expect(report.ok).toBe(false)
    expect(report.reports[0]?.failedAfterInvalidator).toBe(false)
  })

  it('isolates invalidators so one cannot mask another', () => {
    const specs: CheckTraceSpec[] = [
      {check: sequenceCheck, step: 3, invalidator: {kind: 'mutate', files: {'greeting.napl': 'x\n'}}},
      {check: nodeCheck, step: 3, invalidator: {kind: 'mutate', files: {'src/greeting.ts': 'y\n'}}},
    ]
    const report = runTraceValidation(buildSyntheticFixture(), trace, specs, derive)
    expect(report.reports.every((entry) => entry.ok)).toBe(true)
  })

  it('proves an attribution selection clears at runtime when a mutation follows the selection', () => {
    const attributionCheck: TutorialCheck = {
      kind: 'attribution-selected',
      id: 'attr',
      label: 'Selected the line the sentence produced',
      generatedRangeId: 'range-3',
      promptSentenceId: 'sentence-2',
      genId: 'gen-1',
    }
    const withSelect: CanonicalTrace = {
      steps: [
        ...trace.steps,
        {kind: 'select', selection: {generatedRangeId: 'range-3', promptSentenceId: 'sentence-2', genId: 'gen-1'}},
      ],
    }
    const specs: CheckTraceSpec[] = [
      {
        check: attributionCheck,
        step: 4,
        invalidator: {kind: 'mutate', files: {'greeting.napl': `${PROMPT_FIXED}\nedit\n`}},
      },
    ]
    const report = runTraceValidation(buildSyntheticFixture(), withSelect, specs, derive)
    expect(report.reports[0]?.passedAtStep).toBe(true)
    expect(report.reports[0]?.failedAfterInvalidator).toBe(true)
    expect(report.ok).toBe(true)
  })

  it('lets a deletion invalidator break a replay-node check', () => {
    const specs: CheckTraceSpec[] = [
      {check: nodeCheck, step: 3, invalidator: {kind: 'mutate', files: {'src/greeting.ts': null}}},
    ]
    const report = runTraceValidation(buildSyntheticFixture(), trace, specs, derive)
    expect(report.reports[0]?.passedAtStep).toBe(true)
    expect(report.reports[0]?.failedAfterInvalidator).toBe(true)
  })
})
