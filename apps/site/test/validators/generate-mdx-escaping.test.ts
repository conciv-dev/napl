import {describe, expect, it} from 'vitest'
import {escapeMdxProse, fenceRun} from '../../scripts/generate-mdx.ts'

describe('escapeMdxProse escapes MDX-significant characters in prose but never inside code', () => {
  it('escapes a bare < and { in plain prose', () => {
    expect(escapeMdxProse('a < b and {x}')).toBe('a \\< b and \\{x}')
  })

  it('leaves an inline code span untouched even though it contains < and {', () => {
    expect(escapeMdxProse('call `Vec<u8>` with `{a: 1}`')).toBe('call `Vec<u8>` with `{a: 1}`')
  })

  it('escapes prose around an inline code span while leaving the span itself alone', () => {
    expect(escapeMdxProse('a<b then `x<y` then c<d')).toBe('a\\<b then `x<y` then c\\<d')
  })

  it('leaves an entire fenced code block untouched, including < and {', () => {
    const input = ['prose < here', '```', 'fn f<T>() { }', '```', 'more < prose'].join('\n')
    const output = escapeMdxProse(input)
    expect(output).toBe(['prose \\< here', '```', 'fn f<T>() { }', '```', 'more \\< prose'].join('\n'))
  })
})

describe('fenceRun computes a fence longer than any run already inside the body', () => {
  it('returns 4 backticks when the body has no backtick runs', () => {
    expect(fenceRun('plain text', '`')).toBe(4)
  })

  it('returns one more than the longest existing backtick run', () => {
    expect(fenceRun('has a ```triple``` run', '`')).toBe(4)
    expect(fenceRun('has a ````quad```` run', '`')).toBe(5)
  })

  it('returns one more than the longest existing colon run for directive fences', () => {
    expect(fenceRun('nested :::: fence', ':')).toBe(5)
  })
})
