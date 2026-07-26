import {readFileSync, readdirSync} from 'node:fs'
import {resolve} from 'node:path'
import {describe, expect, it} from 'vitest'
import {renderedDocSlugByModule} from '../src/lib/rendered-doc/slug-index'

const renderedDocsDir = resolve(__dirname, '../src/fixtures/rendered-docs')

const readJson = <T>(path: string): T => JSON.parse(readFileSync(path, 'utf8')) as T

describe('renderedDocSlugByModule', () => {
  it('exactly mirrors the module -> slug map of every rendered-doc fixture on disk', () => {
    const files = readdirSync(renderedDocsDir).filter((name) => name.endsWith('.json'))
    const expected: Record<string, string> = {}
    for (const file of files) {
      const slug = file.slice(0, file.length - '.json'.length)
      const {meta} = readJson<{meta: {module: string}}>(resolve(renderedDocsDir, file))
      expect(meta.module).toBeTruthy()
      expect(expected[meta.module]).toBeUndefined()
      expected[meta.module] = slug
    }
    expect(renderedDocSlugByModule).toEqual(expected)
  })
})
