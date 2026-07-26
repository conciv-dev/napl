import {describe, expect, it} from 'vitest'
import {validateReplayFixtures} from '../helpers/validate-replay-fixtures.ts'
import {checkRegistry} from '../helpers/check-registry.ts'
import {buildReplayGraph, previewChecks, previewRegions} from '../../src/lib/replay/preview-graph.ts'
import {replayPreview} from '../../src/lib/replay-preview.ts'

describe('replay and registry validators', () => {
  it('validate-replay-fixtures reports every committed fixture deterministic', async () => {
    const report = await validateReplayFixtures()
    expect(report.ok, `${report.summary}\n${report.failures.join('\n')}`).toBe(true)
  })

  it('check-registry-append-only holds', () => {
    const report = checkRegistry()
    expect(report.ok, `${report.summary}\n${report.errors.join('\n')}`).toBe(true)
  })
})

describe('replay preview graph is deterministic and matches the served bundle', () => {
  it('builds a byte-identical fixture on repeated invocations', () => {
    expect(JSON.stringify(buildReplayGraph())).toBe(JSON.stringify(buildReplayGraph()))
  })

  it('serves exactly the graph, checks, and regions the builders produce', () => {
    expect(replayPreview.fixture).toEqual(buildReplayGraph())
    expect(replayPreview.checks).toEqual(previewChecks())
    expect(replayPreview.regions).toEqual(previewRegions())
  })
})
