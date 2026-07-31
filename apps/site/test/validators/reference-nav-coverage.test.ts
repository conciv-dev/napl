import {readFileSync} from 'node:fs'
import {resolve} from 'node:path'
import {describe, expect, it} from 'vitest'
import referenceData from '../../src/fixtures/reference.json' with {type: 'json'}

const siteRoot = resolve(import.meta.dirname, '../..')
const metaPath = resolve(siteRoot, 'content/docs/meta.json')

interface Meta {
  pages: string[]
}

const linkUrls = (pages: string[]): string[] =>
  pages.flatMap((entry) => {
    const match = /^\[[^\]]*\]\(([^)]+)\)$/.exec(entry)
    return match?.[1] ? [match[1]] : []
  })

describe('every reference module is reachable from the docs page tree', () => {
  const meta = JSON.parse(readFileSync(metaPath, 'utf8')) as Meta
  const links = new Set(linkUrls(meta.pages))
  const modules = referenceData.modules as Array<{name: string}>

  it('finds at least one doc-carrying module to cover', () => {
    expect(modules.length).toBeGreaterThan(0)
  })

  it('lists the reference index in content/docs/meta.json', () => {
    expect(links.has('/docs/reference')).toBe(true)
  })

  it('lists every reference module page in content/docs/meta.json', () => {
    const missing = modules.map((module) => `/docs/reference/${module.name}`).filter((url) => !links.has(url))
    expect(missing).toStrictEqual([])
  })
})
