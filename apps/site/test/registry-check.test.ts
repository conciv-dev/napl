import {readFileSync} from 'node:fs'
import {resolve} from 'node:path'
import {describe, expect, it} from 'vitest'
import {
  type AppendOnlyRegistry,
  checkRegistryAppendOnly,
  compareAppendOnly,
  parseRegistry,
  validateContiguous,
} from '../src/lib/state-codecs/registry-check'

const base: AppendOnlyRegistry = {version: 1, bits: {'what-is-a-prompt': 0, frontmatter: 1}}
const appended: AppendOnlyRegistry = {
  version: 1,
  bits: {'what-is-a-prompt': 0, frontmatter: 1, 'name-your-module': 2, 'the-body-is-the-spec': 3},
}
const mutated: AppendOnlyRegistry = {version: 1, bits: {'what-is-a-prompt': 1, frontmatter: 0}}

describe('registry parse', () => {
  it('parses a valid registry', () => {
    expect(parseRegistry('{"version":1,"bits":{"a":0,"b":1}}')).toEqual({version: 1, bits: {a: 0, b: 1}})
  })

  it('throws when the top level is not an object', () => {
    expect(() => parseRegistry('[]')).toThrow()
  })

  it('throws when the version is not 1', () => {
    expect(() => parseRegistry('{"version":2,"bits":{}}')).toThrow()
  })

  it('throws when an index is not a non-negative integer', () => {
    expect(() => parseRegistry('{"version":1,"bits":{"a":-1}}')).toThrow()
    expect(() => parseRegistry('{"version":1,"bits":{"a":1.5}}')).toThrow()
  })
})

describe('contiguity validation', () => {
  it('accepts indices contiguous from 0', () => {
    expect(validateContiguous(appended)).toEqual([])
  })

  it('rejects a gap in the indices', () => {
    expect(validateContiguous({version: 1, bits: {a: 0, b: 2}}).length).toBeGreaterThan(0)
  })

  it('rejects duplicate indices', () => {
    expect(validateContiguous({version: 1, bits: {a: 0, b: 0}}).length).toBeGreaterThan(0)
  })
})

describe('append-only comparison', () => {
  it('accepts a pure append that keeps every base mapping and adds contiguous indices', () => {
    expect(compareAppendOnly(base, appended)).toEqual([])
  })

  it('rejects a mutated existing mapping', () => {
    expect(compareAppendOnly(base, mutated).length).toBeGreaterThan(0)
  })

  it('rejects a removed base id', () => {
    expect(compareAppendOnly(base, {version: 1, bits: {'what-is-a-prompt': 0}}).length).toBeGreaterThan(0)
  })

  it('rejects a new id occupying an index at or below the base maximum', () => {
    const collide: AppendOnlyRegistry = {version: 1, bits: {'what-is-a-prompt': 0, frontmatter: 1, extra: 1}}
    expect(compareAppendOnly(base, collide).length).toBeGreaterThan(0)
  })
})

describe('append-only check modes', () => {
  it('fails closed in CI mode when no trusted base resolves', () => {
    const result = checkRegistryAppendOnly({
      current: appended,
      trustedBase: null,
      headBase: base,
      registryDirty: false,
      mode: 'ci',
    })
    expect(result.ok).toBe(false)
    expect(result.failedClosed).toBe(true)
    expect(result.skipped).toBe(false)
  })

  it('fails in CI mode when the trusted base shows a mutated mapping', () => {
    const result = checkRegistryAppendOnly({
      current: mutated,
      trustedBase: base,
      headBase: null,
      registryDirty: false,
      mode: 'ci',
    })
    expect(result.ok).toBe(false)
    expect(result.failedClosed).toBe(false)
    expect(result.errors.length).toBeGreaterThan(0)
  })

  it('passes in CI mode for a valid append against the trusted base', () => {
    const result = checkRegistryAppendOnly({
      current: appended,
      trustedBase: base,
      headBase: null,
      registryDirty: false,
      mode: 'ci',
    })
    expect(result.ok).toBe(true)
    expect(result.errors).toEqual([])
  })

  it('skips in local mode when no base is available', () => {
    const result = checkRegistryAppendOnly({
      current: appended,
      trustedBase: null,
      headBase: null,
      registryDirty: false,
      mode: 'local',
    })
    expect(result.ok).toBe(true)
    expect(result.skipped).toBe(true)
  })

  it('skips in local mode when the registry is clean even though a head base exists', () => {
    const result = checkRegistryAppendOnly({
      current: mutated,
      trustedBase: null,
      headBase: base,
      registryDirty: false,
      mode: 'local',
    })
    expect(result.ok).toBe(true)
    expect(result.skipped).toBe(true)
  })

  it('fails in local mode against the head fallback base when the dirty registry mutates a mapping', () => {
    const result = checkRegistryAppendOnly({
      current: mutated,
      trustedBase: null,
      headBase: base,
      registryDirty: true,
      mode: 'local',
    })
    expect(result.ok).toBe(false)
    expect(result.skipped).toBe(false)
  })

  it('passes in local mode against the head fallback for a dirty append', () => {
    const result = checkRegistryAppendOnly({
      current: appended,
      trustedBase: null,
      headBase: base,
      registryDirty: true,
      mode: 'local',
    })
    expect(result.ok).toBe(true)
    expect(result.skipped).toBe(false)
  })
})

describe('committed registry.json', () => {
  it('pins the four part-one lessons to indices 0 through 3', () => {
    const raw = readFileSync(resolve(__dirname, '../content/tutorial/registry.json'), 'utf8')
    const registry = parseRegistry(raw)
    expect(registry.version).toBe(1)
    expect(registry.bits).toMatchObject({
      'what-is-a-prompt': 0,
      frontmatter: 1,
      'name-your-module': 2,
      'the-body-is-the-spec': 3,
    })
    expect(validateContiguous(registry)).toEqual([])
  })
})
