import {execFile} from 'node:child_process'
import {readFile} from 'node:fs/promises'
import {resolve} from 'node:path'
import {promisify} from 'node:util'
import {describe, expect, it} from 'vitest'

const run = promisify(execFile)
const siteRoot = resolve(import.meta.dirname, '../..')
const generator = resolve(siteRoot, 'scripts/generate-mdx.ts')

describe('content/docs/reference and reference-sources.gen.ts match src/fixtures/reference.json', () => {
  it('regenerates byte-identical to the committed .mdx, meta.json, and sources gen file', async () => {
    try {
      await run('node', ['--experimental-strip-types', generator, '--check'], {cwd: siteRoot})
    } catch (error) {
      const stdout = (error as {stdout?: string}).stdout ?? ''
      throw new Error(`content/docs/reference is stale relative to src/fixtures/reference.json.\n\n${stdout}`, {
        cause: error,
      })
    }
  })
})

describe('the query module keeps its multi-source proof case after H2 regrouping', () => {
  it('section query-201-298 carries both query.rs spans, most specific first', async () => {
    const fixturePath = resolve(siteRoot, 'src/fixtures/reference.json')
    const fixture = JSON.parse(await readFile(fixturePath, 'utf8')) as {
      modules: Array<{
        name: string
        sections: Array<{id: string; files: Array<{path: string; lines: [number, number] | null}>}>
      }>
    }
    const query = fixture.modules.find((module) => module.name === 'query')
    expect(query).toBeDefined()
    const section = query?.sections.find((candidate) => candidate.id === 'query-201-298')
    expect(section).toBeDefined()
    expect(section?.files.map((file) => ({path: file.path, lines: file.lines}))).toEqual([
      {path: 'crates/napl/src/query.rs', lines: [228, 255]},
      {path: 'crates/napl/src/query.rs', lines: [1, 483]},
    ])
  })
})
