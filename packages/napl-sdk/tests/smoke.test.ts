import {mkdtempSync, mkdirSync, rmSync, writeFileSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {dirname, join} from 'node:path'
import process from 'node:process'
import {fileURLToPath} from 'node:url'
import {afterAll, beforeAll, expect, test} from 'vitest'

import {createNapl, type Napl} from '../src/index.ts'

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

afterAll(() => {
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

test('the doc route parses as the canonical document', async () => {
  const document = await running().client.doc()
  expect(document).toMatchObject({docVersion: 1, head: null})
})

test('the markdown envelope carries docsVersion 1 and the fixture module', async () => {
  const envelope = await running().client.docsMarkdown()
  expect(envelope.docsVersion).toBe(1)
  expect(envelope.modules).toHaveLength(1)
})

test('an unknown module is a refusal naming it', async () => {
  await expect(running().client.docsMarkdown({modules: ['ghost']})).rejects.toThrow(/ghost/)
})

test('close reaps the child', async () => {
  const other = await createNapl({binary, cwd: workspace})
  expect(other.announcement.port).toBeGreaterThan(0)
  await other.close()
  await expect(other.client.doc()).rejects.toThrow()
  expect(() => process.kill(other.pid, 0)).toThrow()
})
