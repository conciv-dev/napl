import {describe, expect, it} from 'vitest'
import {validateFixture, type ReplayFixture} from '../src/index.ts'
import {buildSyntheticFixture} from './synthetic-fixture.ts'

const clone = (fixture: ReplayFixture): ReplayFixture => JSON.parse(JSON.stringify(fixture)) as ReplayFixture

const codes = (fixture: ReplayFixture): string[] => validateFixture(fixture).issues.map((issue) => issue.code)

describe('fixture validator', () => {
  it('accepts a well-formed synthetic fixture', () => {
    const result = validateFixture(buildSyntheticFixture())
    expect(result.issues).toEqual([])
    expect(result.valid).toBe(true)
  })

  it('rejects a node whose id is not its content address', () => {
    const fixture = clone(buildSyntheticFixture())
    const node = fixture.nodes[0]
    if (node) node.tree = {...node.tree, 'injected.ts': {mode: 'file', content: 'tampered'}}
    expect(codes(fixture)).toContain('node-address')
  })

  it('rejects a dangling edge reference', () => {
    const fixture = clone(buildSyntheticFixture())
    const edge = fixture.edges[0]
    if (edge) edge.targetNodeId = 'deadbeef'
    expect(codes(fixture)).toContain('edge-dangling')
  })

  it('rejects an edgeId that does not match its derivation', () => {
    const fixture = clone(buildSyntheticFixture())
    const edge = fixture.edges[0]
    if (edge) edge.edgeId = `${edge.edgeId}00`
    expect(codes(fixture)).toContain('edge-id')
  })

  it('rejects a duplicate matching tuple', () => {
    const fixture = clone(buildSyntheticFixture())
    const first = fixture.edges[0]
    if (first) fixture.edges.push({...first})
    const found = codes(fixture)
    expect(found).toContain('edge-duplicate')
    expect(found).toContain('match-collision')
  })

  it('rejects a tampered result hash', () => {
    const fixture = clone(buildSyntheticFixture())
    const edge = fixture.edges[0]
    if (edge) edge.result.stdout = 'a different reply the learner never produced'
    expect(codes(fixture)).toContain('result-hash')
  })

  it('rejects an error-classed edge that does not target its pre-command node', () => {
    const fixture = clone(buildSyntheticFixture())
    const errorEdge = fixture.edges.find((edge) => edge.result.class === 'error')
    const someNode = fixture.nodes.find((node) => node.nodeId !== errorEdge?.preCommandNodeId)
    if (errorEdge && someNode) {
      errorEdge.targetNodeId = someNode.nodeId
    }
    expect(codes(fixture)).toContain('error-edge')
  })

  it('rejects an unsupported normalization version', () => {
    const fixture = clone(buildSyntheticFixture())
    fixture.normalizationVersion = 99
    expect(codes(fixture)).toContain('normalization-version')
  })

  it('rejects an unknown workflow actionId on an edge', () => {
    const fixture = clone(buildSyntheticFixture())
    const edge = fixture.edges[0]
    if (edge) (edge as {actionId?: string}).actionId = 'not-a-real-action'
    expect(codes(fixture)).toContain('action-id')
  })

  it('rejects a sourceNodeId that is neither the start node nor any edge target', () => {
    const fixture = clone(buildSyntheticFixture())
    const edge = fixture.edges.find((candidate) => candidate.preCommandNodeId !== fixture.startNodeId)
    if (edge) edge.sourceNodeId = edge.preCommandNodeId
    const found = codes(fixture)
    expect(found).toContain('edge-source')
  })

  it('requires the recorded normalization exclusion list to match the version policy', () => {
    const missing = clone(buildSyntheticFixture())
    ;(missing as {normalizationExclusions?: unknown}).normalizationExclusions = undefined
    expect(codes(missing)).toContain('normalization-exclusions')
    const wrong = clone(buildSyntheticFixture())
    wrong.normalizationExclusions = ['target/']
    expect(codes(wrong)).toContain('normalization-exclusions')
  })

  it('rejects an attribution record that resolves to no node', () => {
    const fixture = clone(buildSyntheticFixture())
    const record = fixture.attributions[0]
    if (record) record.nodeId = 'deadbeef'
    expect(codes(fixture)).toContain('attribution-dangling')
  })

  it('gates on the required toolchain contract version', () => {
    const fixture = buildSyntheticFixture()
    expect(validateFixture(fixture, {requiredContractVersion: 'test-contract-1'}).valid).toBe(true)
    expect(codes(fixture)).not.toContain('contract-gate')
    const stale = validateFixture(fixture, {requiredContractVersion: 'test-contract-2'})
    expect(stale.issues.map((issue) => issue.code)).toContain('contract-gate')
  })
})
