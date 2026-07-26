import {describe, expect, it} from 'vitest'
import {resolveShowcaseModule, showcaseSearchFor, validateShowcaseSearch} from '../src/lib/showcase-search'

const modules = ['toolchain-cli', 'toolchain-core', 'toolchain-gen']

describe('validateShowcaseSearch', () => {
  it('keeps a non-empty string module', () => {
    expect(validateShowcaseSearch({module: 'toolchain-core'})).toEqual({module: 'toolchain-core'})
  })

  it('drops a missing module', () => {
    expect(validateShowcaseSearch({})).toEqual({})
  })

  it('drops a non-string module', () => {
    expect(validateShowcaseSearch({module: 123})).toEqual({})
  })

  it('drops an empty string module', () => {
    expect(validateShowcaseSearch({module: ''})).toEqual({})
  })
})

describe('resolveShowcaseModule', () => {
  it('returns the first module when none requested', () => {
    expect(resolveShowcaseModule(undefined, modules)).toBe('toolchain-cli')
  })

  it('returns a requested valid module', () => {
    expect(resolveShowcaseModule('toolchain-gen', modules)).toBe('toolchain-gen')
  })

  it('falls back to the first module for an unknown request', () => {
    expect(resolveShowcaseModule('does-not-exist', modules)).toBe('toolchain-cli')
  })

  it('returns empty string when there are no modules', () => {
    expect(resolveShowcaseModule('anything', [])).toBe('')
    expect(resolveShowcaseModule(undefined, [])).toBe('')
  })
})

describe('showcaseSearchFor', () => {
  it('produces an empty search for the default module (clean canonical url)', () => {
    expect(showcaseSearchFor('toolchain-cli', modules)).toEqual({})
  })

  it('produces a module search for a non-default module', () => {
    expect(showcaseSearchFor('toolchain-gen', modules)).toEqual({module: 'toolchain-gen'})
  })

  it('produces an empty search for an empty module', () => {
    expect(showcaseSearchFor('', modules)).toEqual({})
  })

  it('round-trips a non-default selection back through resolve', () => {
    const search = showcaseSearchFor('toolchain-core', modules)
    expect(resolveShowcaseModule(search.module, modules)).toBe('toolchain-core')
  })

  it('round-trips a default selection (empty search) back to the default', () => {
    const search = showcaseSearchFor('toolchain-cli', modules)
    expect(resolveShowcaseModule(search.module, modules)).toBe('toolchain-cli')
  })
})
