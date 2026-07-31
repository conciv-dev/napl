import {readFileSync} from 'node:fs'
import {resolve} from 'node:path'
import {describe, expect, it} from 'vitest'

const siteRoot = resolve(import.meta.dirname, '../..')

function headOf(route: string): string {
  const path = resolve(siteRoot, `dist/client${route}/index.html`)
  return readFileSync(path, 'utf8')
}

function canonicalHref(html: string): string | null {
  const match = /<link rel="canonical" href="([^"]+)"/.exec(html)
  return match?.[1] ?? null
}

function ogUrlContent(html: string): string | null {
  const match = /<meta property="og:url" content="([^"]+)"/.exec(html)
  return match?.[1] ?? null
}

describe('rel=canonical and og:url are pinned to the current route, not the site root', () => {
  it('/docs/reference/query canonicalizes to its own path', () => {
    const html = headOf('/docs/reference/query')
    expect(canonicalHref(html)).toBe('https://napl.dev/docs/reference/query')
    expect(ogUrlContent(html)).toBe('https://napl.dev/docs/reference/query')
  })

  it('/docs/quickstart canonicalizes to its own path', () => {
    const html = headOf('/docs/quickstart')
    expect(canonicalHref(html)).toBe('https://napl.dev/docs/quickstart')
    expect(ogUrlContent(html)).toBe('https://napl.dev/docs/quickstart')
  })

  it('the site root still canonicalizes to itself', () => {
    const html = headOf('')
    expect(canonicalHref(html)).toBe('https://napl.dev/')
    expect(ogUrlContent(html)).toBe('https://napl.dev/')
  })
})
