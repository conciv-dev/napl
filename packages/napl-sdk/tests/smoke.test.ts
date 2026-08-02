import {mkdtempSync, mkdirSync, rmSync, writeFileSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {dirname, join} from 'node:path'
import process from 'node:process'
import {fileURLToPath} from 'node:url'
import {afterAll, beforeAll, expect, test} from 'vitest'

import {createNapl, isDocsEnvelope, type Napl} from '../src/index.ts'

const packageRoot = join(dirname(fileURLToPath(import.meta.url)), '..')

const binary = process.env.NAPL_BIN ?? join(packageRoot, '..', '..', 'target', 'debug', 'napl')

const PROMPT = `---
module: leaf
deps: []
targets: [rust]
---
:::docs
# The leaf module

One greeting, exposed once.
:::
# leaf

Expose a greeting.
`

const fixtureWorkspace = (): string => {
  const root = mkdtempSync(join(tmpdir(), 'napl-sdk-'))
  mkdirSync(join(root, '.napl'), {recursive: true})
  mkdirSync(join(root, 'crates', 'leaf'), {recursive: true})
  writeFileSync(join(root, 'crates', 'leaf', 'leaf.napl'), PROMPT)
  return root
}

let workspace = ''
let napl: Napl | null = null

beforeAll(async () => {
  workspace = fixtureWorkspace()
  napl = await createNapl({binary, cwd: workspace})
})

afterAll(async () => {
  await napl?.close()
  napl = null
  rmSync(workspace, {recursive: true, force: true})
})

const running = (): Napl => {
  if (napl === null) throw new Error('the server did not start')
  return napl
}

test('the announcement names the port it bound and the workspace it attached to', () => {
  const {announcement} = running()
  expect(announcement.port).toBeGreaterThan(0)
  expect(announcement.workspace.length).toBeGreaterThan(0)
})

test('the identity expression answers with the canonical document', async () => {
  const document = await running().client.q({expr: '.'})
  expect(document).toMatchObject({docVersion: 1, head: null})
})

test('a markdown reading answers with the docs envelope for what the expression selects', async () => {
  const envelope = await running().client.q({expr: '.', output: 'markdown'})
  expect(isDocsEnvelope(envelope)).toBe(true)
  if (!isDocsEnvelope(envelope)) throw new Error('not an envelope')
  expect(envelope.docsVersion).toBe(1)
  expect(envelope.modules).toHaveLength(1)
})

test('an expression producing one result answers with it, and several with all of them', async () => {
  expect(await running().client.q({expr: '.modules[].name'})).toBe('leaf')
  expect(await running().client.q({expr: '.modules[].name, .docVersion'})).toEqual(['leaf', 1])
})

test('a raw reading answers with the bytes the command line wrote', async () => {
  const name = await running().client.q({expr: '.modules[0].name', raw: true})
  expect(name).toBe('leaf\n')
})

test('the working tree reading is the one the flag names', async () => {
  const document = await running().client.q({expr: '.', workingTree: true})
  expect(document).toMatchObject({docVersion: 1})
})

test('an expression the command line refuses is a refusal naming why', async () => {
  await expect(running().client.q({expr: 'now'})).rejects.toThrow(/now/)
})

test('a rendering nobody offers is a refusal naming the one that exists', async () => {
  await expect(running().client.q({expr: '.', output: 'html'})).rejects.toThrow(/markdown/)
})

test('the description names the routes the client talks to', async () => {
  const spec = await running().client.openapi()
  expect(spec).toMatchObject({paths: {'/q': {}, '/events': {}, '/openapi.json': {}}})
})

test('close reaps the child', async () => {
  const other = await createNapl({binary, cwd: workspace})
  expect(other.announcement.port).toBeGreaterThan(0)
  await other.close()
  await expect(other.client.q({expr: '.'})).rejects.toThrow()
  expect(() => process.kill(other.pid, 0)).toThrow()
})
