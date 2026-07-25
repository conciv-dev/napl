import {mkdir, mkdtemp, rm, writeFile} from 'node:fs/promises'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import {afterEach, expect, test} from 'vitest'
import {
  WORKER_LIMIT_KIB,
  WORKER_NAME,
  formatWorkerOverBudget,
  measureSizes,
  measureWorker,
  parseSizes,
  parseWorkerSize,
  renderSizes,
  workerIsBuilt,
  workerIsOverBudget,
  type WorkerReport,
} from '../src/measure.ts'

let root = ''

afterEach(async () => {
  if (root !== '') await rm(root, {recursive: true, force: true})
  root = ''
})

async function scaffold(entries: {dir: string; name: string; dist?: Record<string, string>}[]) {
  root = await mkdtemp(join(tmpdir(), 'napl-bundle-size-'))
  await mkdir(join(root, 'packages'), {recursive: true})
  for (const entry of entries) {
    await mkdir(join(root, entry.dir, 'dist'), {recursive: true})
    await writeFile(join(root, entry.dir, 'package.json'), JSON.stringify({name: entry.name, private: true}))
    for (const [file, content] of Object.entries(entry.dist ?? {})) {
      await writeFile(join(root, entry.dir, 'dist', file), content)
    }
  }
}

test('measureSizes reports package dists with gzip and raw bytes', async () => {
  await scaffold([
    {dir: 'packages/editor', name: '@napl-lang/editor', dist: {'index.js': 'export const answer = 42\n'.repeat(50)}},
    {dir: 'packages/empty', name: '@napl-lang/empty'},
  ])
  const sizes = measureSizes(root)
  expect(sizes.map((size) => size.name)).toEqual(['@napl-lang/editor'])
  const editor = sizes[0]
  expect(editor?.files).toBe(1)
  expect(editor?.raw).toBe('export const answer = 42\n'.repeat(50).length)
  expect(editor?.gzip).toBeGreaterThan(0)
  expect(editor?.gzip).toBeLessThan(editor?.raw ?? 0)
})

test('measureSizes lists the wasm pkg as its own entry, ahead of the packages', async () => {
  root = await mkdtemp(join(tmpdir(), 'napl-bundle-size-'))
  await mkdir(join(root, 'packages/napl-wasm/pkg'), {recursive: true})
  await writeFile(
    join(root, 'packages/napl-wasm/package.json'),
    JSON.stringify({name: '@napl-lang/wasm', private: true}),
  )
  await writeFile(join(root, 'packages/napl-wasm/pkg/napl_wasm_bg.wasm'), 'wasm'.repeat(100))
  await writeFile(join(root, 'packages/napl-wasm/pkg/napl_wasm.js'), 'glue'.repeat(100))
  const sizes = measureSizes(root)
  expect(sizes[0]?.name).toBe('wasm pkg (packages/napl-wasm/pkg)')
  expect(sizes[0]?.files).toBe(2)
})

test('measureSizes tolerates a repo without a packages directory', async () => {
  const bare = await mkdtemp(join(tmpdir(), 'napl-bare-'))
  expect(measureSizes(bare)).toEqual([])
  await rm(bare, {recursive: true, force: true})
})

test('renderSizes diffs gzip sizes against a baseline', () => {
  const current = parseSizes(JSON.stringify([{name: '@napl-lang/editor', raw: 10240, gzip: 3072, files: 1}]))
  const baseline = parseSizes(JSON.stringify([{name: '@napl-lang/editor', raw: 9216, gzip: 2048, files: 1}]))
  const output = renderSizes(current, baseline)
  expect(output).toContain('| @napl-lang/editor | 3.0 kB | +1.0 kB (+50.0%) | 10.0 kB | 1 |')
  expect(output).toContain('**3.0 kB gzip total** (+1.0 kB (+50.0%) vs main)')
  expect(renderSizes(current, null)).toContain('**3.0 kB gzip total**\n')
  expect(renderSizes(current, [])).toContain('| new |')
})

test('parseWorkerSize reads the raw and gzip totals from wrangler output', () => {
  expect(parseWorkerSize('Total Upload: 8838.06 KiB / gzip: 1755.50 KiB\nNo bindings found.')).toEqual({
    raw: Math.round(8838.06 * 1024),
    gzip: Math.round(1755.5 * 1024),
  })
})

test('parseWorkerSize throws when the totals are absent or malformed', () => {
  const malformedWranglerOutputs = [
    '',
    'gzip: 47 KiB',
    'Total Upload: 100 KiB',
    'Total Upload: . KiB / gzip: . KiB',
    'Total Upload: 1.2.3 KiB / gzip: 4.5.6 KiB',
    'Total Upload: KiB / gzip: KiB',
  ]
  for (const output of malformedWranglerOutputs) {
    expect(() => parseWorkerSize(output), output).toThrow(/could not read the worker size/i)
  }
})

const overBudget: WorkerReport = {
  size: {name: WORKER_NAME, raw: 19_061 * 1024, gzip: 3490 * 1024, files: 3},
  chunks: [
    {file: 'assets/napl-wasm.browser.js', gzip: 280 * 1024},
    {file: 'assets/emacs-lisp.js', gzip: 191 * 1024},
  ],
}

function reportOf(gzipKib: number): WorkerReport {
  return {size: {name: WORKER_NAME, raw: gzipKib * 4096, gzip: gzipKib * 1024, files: 1}, chunks: []}
}

test('the worker budget is Cloudflare 3 MiB, in bytes', () => {
  expect(WORKER_LIMIT_KIB * 1024).toBe(3 * 1024 * 1024)
})

test('workerIsOverBudget fires only past the limit', () => {
  expect(workerIsOverBudget(reportOf(WORKER_LIMIT_KIB), WORKER_LIMIT_KIB)).toBe(false)
  expect(workerIsOverBudget(reportOf(WORKER_LIMIT_KIB - 1), WORKER_LIMIT_KIB)).toBe(false)
  expect(
    workerIsOverBudget(
      {...reportOf(WORKER_LIMIT_KIB), size: {...reportOf(WORKER_LIMIT_KIB).size, gzip: WORKER_LIMIT_KIB * 1024 + 1}},
      WORKER_LIMIT_KIB,
    ),
  ).toBe(true)
  expect(workerIsOverBudget(reportOf(3490), WORKER_LIMIT_KIB)).toBe(true)
})

test('parseWorkerSize reads the real total, not an earlier line that looks like one', () => {
  const output = [
    '| assets/Total Upload: 1 KiB / gzip: 1 KiB.js | esm | 12.00 KiB |',
    'Total Upload: 10016.85 KiB / gzip: 5220.11 KiB',
  ].join('\n')
  expect(parseWorkerSize(output).gzip).toBe(Math.round(5220.11 * 1024))
})

test('parseWorkerSize reads colorized wrangler output', () => {
  const escape = String.fromCharCode(27)
  const output = `Total Upload: ${escape}[33m10016.85 KiB / gzip: 2220.11 KiB${escape}[39m`
  expect(parseWorkerSize(output).gzip).toBe(Math.round(2220.11 * 1024))
})

test('parseWorkerSize refuses ambiguous output with more than one total', () => {
  const output = ['Total Upload: 10 KiB / gzip: 5 KiB', 'Total Upload: 20 KiB / gzip: 9000 KiB'].join('\n')
  expect(() => parseWorkerSize(output)).toThrow(/exactly one wrangler size line, found 2/)
})

test('parseSizes tolerates an unusable baseline instead of crashing the gate', () => {
  expect(parseSizes('')).toEqual([])
  expect(parseSizes('<!DOCTYPE html>404')).toEqual([])
  expect(parseSizes('{"not": "an array"}')).toEqual([])
})

test('measureWorker refuses to silently skip when the site is not built', async () => {
  const unbuilt = await mkdtemp(join(tmpdir(), 'napl-unbuilt-'))
  expect(workerIsBuilt(unbuilt)).toBe(false)
  expect(() => measureWorker(unbuilt)).toThrow(/dist\/server is missing/)
  await rm(unbuilt, {recursive: true, force: true})
})

test('formatWorkerOverBudget reports the overage and names the largest chunks', () => {
  const message = formatWorkerOverBudget(overBudget, WORKER_LIMIT_KIB)
  expect(message).toContain(WORKER_NAME)
  expect(message).toContain('3490.0 KiB gzip')
  expect(message).toContain(`over the ${WORKER_LIMIT_KIB} KiB budget`)
  expect(message).toContain('assets/napl-wasm.browser.js')
  expect(message).toContain('ClientOnly')
})

test('formatWorkerOverBudget points at the real remedy, never at deleting chunks', () => {
  const message = formatWorkerOverBudget(overBudget, WORKER_LIMIT_KIB)
  expect(message).toContain('lazy()')
  expect(message).toContain('apps/site/src/components/mermaid.tsx')
  expect(message).not.toContain('trimServerBundle')
})
