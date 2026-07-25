import {existsSync} from 'node:fs'
import {dirname, join, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'
import {describe, expect, it} from 'vitest'
import {validateFixture} from '@napl-lang/editor'
import {recordFixture, type Recipe} from '../scripts/record-replay.ts'

const here = dirname(fileURLToPath(import.meta.url))
const repoRoot = resolve(here, '../../..')
const binary = process.env.NAPL_BIN ?? join(repoRoot, 'rust/target/debug/napl')
const hasBinary = existsSync(binary)

const FIXED = '2026-07-25T00:00:00.000Z'

const recipe: Recipe = {
  lessonId: 'synthetic-deterministic',
  recipeId: 'deterministic-gates',
  toolchainContractVersion: 'napl-debug-t0',
  model: {name: 'none'},
  defaultFixedNow: FIXED,
  starter: {'greeting.napl': 'this file has no frontmatter block\n'},
  steps: [
    {kind: 'command', commandId: 'gen', target: 'typescript'},
    {kind: 'mutate', files: {'greeting.napl': '---\ntargets: [typescript]\n---\n# Greeting\n'}},
    {kind: 'command', commandId: 'gen', target: 'typescript'},
    {kind: 'mutate', files: {'greeting.napl': '---\nmodule: greeting\ntargets: [typescript]\n---\n# Greeting\n'}},
    {kind: 'command', commandId: 'reconcile', target: 'typescript'},
    {kind: 'command', commandId: 'reconcile', target: 'react'},
  ],
}

describe.skipIf(!hasBinary)('recording harness over deterministic CLI paths', () => {
  it('drives the real napl CLI and produces a valid, self-consistent fixture', () => {
    const fixture = recordFixture(recipe)
    expect(validateFixture(fixture).issues).toEqual([])
  })

  it('records error edges for gate failures, targeting the pre-command node', () => {
    const fixture = recordFixture(recipe)
    const errorEdges = fixture.edges.filter((edge) => edge.result.class === 'error')
    expect(errorEdges.length).toBe(2)
    for (const edge of errorEdges) {
      expect(edge.targetNodeId).toBe(edge.preCommandNodeId)
      expect(edge.result.exitCode).not.toBe(0)
    }
  })

  it('records no-op edges for commands that change nothing, without a model call', () => {
    const fixture = recordFixture(recipe)
    const noopEdges = fixture.edges.filter((edge) => edge.result.class === 'noop')
    expect(noopEdges.length).toBe(2)
    for (const edge of noopEdges) {
      expect(edge.targetNodeId).toBe(edge.preCommandNodeId)
      expect(edge.result.exitCode).toBe(0)
    }
  })

  it('records sourceNodeId as the preceding edge target, distinct from preCommandNodeId after a mutation', () => {
    const fixture = recordFixture(recipe)
    const secondGen = fixture.edges[1]
    expect(secondGen).toBeDefined()
    if (secondGen) {
      expect(secondGen.sourceNodeId).not.toBe(secondGen.preCommandNodeId)
      expect(secondGen.sourceNodeId).toBe(fixture.edges[0]?.targetNodeId)
    }
    for (const edge of fixture.edges) {
      expect(
        edge.sourceNodeId === fixture.startNodeId || fixture.edges.some((e) => e.targetNodeId === edge.sourceNodeId),
      ).toBe(true)
    }
  })

  it('pins the toolchain binary digest and records NAPL_FIXED_NOW per edge', () => {
    const fixture = recordFixture(recipe)
    expect(fixture.manifest.binaryDigest).toMatch(/^sha256:[0-9a-f]{64}$/)
    for (const edge of fixture.edges) expect(edge.fixedNow).toBe(FIXED)
  })

  it('is byte-reproducible across two recordings', () => {
    const a = recordFixture(recipe)
    const b = recordFixture(recipe)
    expect(JSON.stringify(b)).toBe(JSON.stringify(a))
  })

  it('is failure-atomic: a recipe that repeats a command from the same state throws before writing', () => {
    const broken: Recipe = {
      ...recipe,
      steps: [
        {kind: 'command', commandId: 'gen', target: 'typescript'},
        {kind: 'command', commandId: 'gen', target: 'typescript'},
      ],
    }
    expect(() => recordFixture(broken)).toThrow(/duplicate matching tuple/)
  })
})
