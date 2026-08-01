import {existsSync, readFileSync, readdirSync} from 'node:fs'
import {readFile} from 'node:fs/promises'
import {resolve} from 'node:path'
import {describe, expect, it} from 'vitest'

const siteRoot = resolve(import.meta.dirname, '../..')
const clientDir = resolve(siteRoot, 'dist/client/assets')

const MIN_EXCERPT_LENGTH = 40
const PROBE_COUNT = 5

function distinctiveExcerptProbes(sectionSources: Record<string, {code: string | null}[]>): string[] {
  const probes: string[] = []
  for (const sources of Object.values(sectionSources)) {
    for (const source of sources) {
      if (!source.code) continue
      const line = source.code.split('\n').find((candidate) => candidate.trim().length >= MIN_EXCERPT_LENGTH)
      if (line) probes.push(line.trim())
      if (probes.length >= PROBE_COUNT) return probes
    }
  }
  return probes
}

describe('reference-sources.gen.ts never reaches the client bundle', () => {
  it('finds no distinctive source-excerpt text in dist/client', async () => {
    if (!existsSync(clientDir)) {
      throw new Error('dist/client/assets is missing. Build the site first: pnpm --filter site run build')
    }
    const genPath = resolve(siteRoot, 'src/lib/reference-sources.gen.ts')
    const gen = await readFile(genPath, 'utf8')
    const sentinelMatch = /REFERENCE_SOURCES_GEN_SERVER_ONLY_SENTINEL/.exec(gen)
    expect(sentinelMatch).not.toBeNull()

    const {sectionSources} = (await import(genPath)) as {sectionSources: Record<string, {code: string | null}[]>}
    const probes = distinctiveExcerptProbes(sectionSources)
    expect(probes.length).toBeGreaterThan(0)

    const clientFiles = readdirSync(clientDir).filter((name) => name.endsWith('.js'))
    expect(clientFiles.length).toBeGreaterThan(0)

    const leaks: string[] = []
    for (const file of clientFiles) {
      const contents = readFileSync(resolve(clientDir, file), 'utf8')
      for (const probe of probes) {
        if (contents.includes(probe)) leaks.push(`${file}: ${probe}`)
      }
      if (contents.includes('REFERENCE_SOURCES_GEN_SERVER_ONLY_SENTINEL')) leaks.push(`${file}: sentinel`)
    }
    expect(leaks).toEqual([])
  })
})
