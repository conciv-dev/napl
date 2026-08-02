import {readFile} from 'node:fs/promises'
import {fileURLToPath} from 'node:url'
import {beforeAll, describe, expect, it} from 'vitest'
import {
  attributionAtFileLine,
  attributionAtPromptLine,
  bodyLineMap,
  blameReplay,
  driftDetect,
  initNaplWasm,
  maplParse,
  parseFrontmatterDiagnostics,
  scanDocument,
  type BlameLine,
} from '../index.js'
import {findPromptFile} from '../../../tools/test-support/find-prompt.ts'

const repoFile = (path: string): string => fileURLToPath(new URL(`../../../${path}`, import.meta.url))

const read = (path: string): Promise<string> => readFile(repoFile(path), 'utf8')

const readPrompt = (moduleName: string): Promise<string> => {
  const found = findPromptFile(repoFile('src'), moduleName)
  if (!found) {
    throw new Error(`could not locate the ${moduleName} prompt under src/`)
  }
  return readFile(found, 'utf8')
}

beforeAll(async () => {
  await initNaplWasm()
})

describe('@napl-lang/wasm bindings', () => {
  it('surfaces an error diagnostic for a document without frontmatter', () => {
    const diagnostics = parseFrontmatterDiagnostics('no frontmatter here')
    expect(diagnostics).toHaveLength(1)
    expect(diagnostics[0].severity).toBe('error')
  })
})

describe.skip('@napl-lang/wasm bindings over real src fixtures (skipped: legacy src/ fixture tree deleted in f754e10, wasm package orphaned, revival docketed)', () => {
  it('reports no frontmatter diagnostics for a valid prompt', async () => {
    const content = await readPrompt('body_lines')
    expect(parseFrontmatterDiagnostics(content)).toEqual([])
  })

  it('scans module value and regions from a real prompt', async () => {
    const content = await readPrompt('body_lines')
    const scan = scanDocument(content)
    expect(scan.frontmatter.present).toBe(true)
    expect(scan.body.present).toBe(true)
    expect(scan.module_value?.value).toBe('body_lines')
  })

  it('maps document body lines', async () => {
    const content = await readPrompt('body_lines')
    const map = bodyLineMap(content)
    expect(map.body_start_line).toBeGreaterThan(0)
    expect(map.lines.length).toBeGreaterThan(0)
  })

  it('parses real .mapl documents with the kind-to-severity invariant', async () => {
    const severityForKind: Record<string, string> = {
      ambiguity: 'error',
      assumption: 'warning',
      'no-op': 'warning',
      note: 'info',
    }
    const modules = ['body_lines', 'schemas_journal', 'targets', 'reverse']
    const seenKinds = new Set<string>()
    for (const moduleName of modules) {
      const entries = maplParse(await read(`src/.napl/mapl/${moduleName}.mapl`))
      expect(entries.length).toBeGreaterThan(0)
      for (const entry of entries) {
        seenKinds.add(entry.kind)
        expect(entry.severity).toBe(severityForKind[entry.kind])
        expect(entry.prompt_lines.start).toBeGreaterThanOrEqual(1)
        expect(entry.prompt_lines.end).toBeGreaterThanOrEqual(entry.prompt_lines.start)
        expect(typeof entry.message).toBe('string')
        expect(entry.suggestion === null || typeof entry.suggestion === 'string').toBe(true)
      }
    }
    expect(seenKinds.size).toBeGreaterThan(1)

    const documentWithNoEntries = 'module: sample\ntarget: rust\nentries: []\n'
    expect(maplParse(documentWithNoEntries)).toEqual([])
  })

  it('looks up attribution in both directions', async () => {
    const attribution = await read('src/.napl/attribution/blame_render.yaml')
    const firstPromptLine = Number(attribution.match(/entries:\s*-\s*promptLines:\s*-\s*(\d+)/)?.[1])
    expect(Number.isInteger(firstPromptLine)).toBe(true)
    const forward = attributionAtPromptLine(attribution, firstPromptLine)
    expect(forward.length).toBeGreaterThan(0)
    expect(forward[0].file).toBe('blame_render/src/lib.rs')

    const reverse = attributionAtFileLine(attribution, forward[0].file, forward[0].lines.start)
    expect(reverse.some((entry) => entry.prompt_lines.start === firstPromptLine)).toBe(true)
  })

  it('replays blame from a real journal', async () => {
    const journal = await read('src/.napl/journal.jsonl')
    const path = '.napl/src/rust/schemas_journal/src/lib.rs'
    const lines = blameReplay(journal, path) as BlameLine[]
    expect(Array.isArray(lines)).toBe(true)
    expect(lines.length).toBeGreaterThan(0)
    expect(lines.every((line) => Number.isInteger(line.gen))).toBe(true)

    const single = blameReplay(journal, path, 1) as BlameLine | null
    expect(single?.line).toBe(1)
  })

  it('detects drift against recorded map hashes', async () => {
    const mapJson = await read('src/.napl/map.json')
    const cleanPath = '.napl/src/rust/extensions/Cargo.toml'
    const cleanContent = await read(`src/${cleanPath}`)
    const contents = {
      [cleanPath]: cleanContent,
      '.napl/src/rust/extensions/src/lib.rs': 'edited by hand\n',
    }
    const drift = driftDetect(mapJson, JSON.stringify(contents))
    const clean = drift.find((file) => file.file === cleanPath)
    const edited = drift.find((file) => file.file === '.napl/src/rust/extensions/src/lib.rs')
    const missing = drift.find((file) => file.status === 'missing')
    expect(clean?.status).toBe('clean')
    expect(edited?.status).toBe('edited')
    expect(missing).toBeDefined()
  })
})
