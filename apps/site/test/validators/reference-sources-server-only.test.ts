import {existsSync, readFileSync, readdirSync} from 'node:fs'
import {readFile} from 'node:fs/promises'
import {resolve} from 'node:path'
import {describe, expect, it} from 'vitest'

const siteRoot = resolve(import.meta.dirname, '../..')
const clientDir = resolve(siteRoot, 'dist/client/assets')

describe('reference-sources.gen.ts never reaches the client bundle', () => {
  it('finds no distinctive source-excerpt text in dist/client', async () => {
    if (!existsSync(clientDir)) {
      throw new Error('dist/client/assets is missing. Build the site first: pnpm --filter site run build')
    }
    const genPath = resolve(siteRoot, 'src/lib/reference-sources.gen.ts')
    const gen = await readFile(genPath, 'utf8')
    const sentinelMatch = /REFERENCE_SOURCES_GEN_SERVER_ONLY_SENTINEL/.exec(gen)
    expect(sentinelMatch).not.toBeNull()

    const distinctivePhrase = 'Canonically serialize one jaq value'
    expect(gen.includes(distinctivePhrase)).toBe(true)

    const clientFiles = readdirSync(clientDir).filter((name) => name.endsWith('.js'))
    expect(clientFiles.length).toBeGreaterThan(0)

    const leaks: string[] = []
    for (const file of clientFiles) {
      const contents = readFileSync(resolve(clientDir, file), 'utf8')
      if (contents.includes(distinctivePhrase)) leaks.push(file)
      if (contents.includes('REFERENCE_SOURCES_GEN_SERVER_ONLY_SENTINEL')) leaks.push(file)
    }
    expect(leaks).toEqual([])
  })
})
