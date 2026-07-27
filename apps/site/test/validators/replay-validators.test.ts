import {beforeAll, describe, expect, it} from 'vitest'
import type {ReplayFixture} from '@napl-lang/editor/replay'
import {deterministicStageReplay, validateReplayFixtures, type DiagnoseFn} from '../helpers/validate-replay-fixtures.ts'
import {checkRegistry} from '../helpers/check-registry.ts'
import {buildReplayGraph as buildSyntheticGraph, eid} from '../helpers/replay-graph.ts'
import {buildReplayGraph, previewChecks, previewRegions} from '../../src/lib/replay/preview-graph.ts'
import {replayPreview} from '../../src/lib/replay-preview.ts'

const withEdgeClass = (fixture: ReplayFixture, edgeId: string, cls: 'ok' | 'noop' | 'error'): ReplayFixture => ({
  ...fixture,
  edges: fixture.edges.map((edge) => (edge.edgeId === edgeId ? {...edge, result: {...edge.result, class: cls}} : edge)),
})

describe('replay and registry validators', () => {
  let diagnose: DiagnoseFn

  beforeAll(async () => {
    const wasm = await import('@napl-lang/wasm')
    await wasm.initNaplWasm()
    diagnose = (content) => wasm.parseFrontmatterDiagnostics(content)
  })

  it('validate-replay-fixtures reports every committed fixture deterministic', async () => {
    const report = await validateReplayFixtures({diagnose})
    expect(report.ok, `${report.summary}\n${report.failures.join('\n')}`).toBe(true)
  })

  it('deterministic-stage re-run reproduces the synthetic graph transitions from stored input trees', () => {
    const failures = deterministicStageReplay(buildSyntheticGraph(), diagnose, 'synthetic')
    expect(failures, failures.join('\n')).toEqual([])
  })

  it('deterministic-stage re-run rejects a fixture that records success for a deterministically failing input', () => {
    const tampered = withEdgeClass(buildSyntheticGraph(), eid('err'), 'ok')
    const failures = deterministicStageReplay(tampered, diagnose, 'tampered')
    expect(
      failures.some((failure) => failure.includes('deterministic parse/frontmatter stage re-run produced a rejection')),
    ).toBe(true)
  })

  it('deterministic-stage re-run rejects a fixture that records a parse error for a cleanly parsing input', () => {
    const tampered = withEdgeClass(buildSyntheticGraph(), eid('flagged'), 'error')
    const failures = deterministicStageReplay(tampered, diagnose, 'tampered')
    expect(
      failures.some((failure) =>
        failure.includes('deterministic parse/frontmatter stage re-run produced a clean parse'),
      ),
    ).toBe(true)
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
