import {execFile} from 'node:child_process'
import {resolve} from 'node:path'
import {promisify} from 'node:util'
import {afterAll, beforeAll, describe, inject, it} from 'vitest'
import {expect} from 'playwright/test'
import {chromium, type Browser} from 'playwright'

const E2E_ORIGIN = inject('e2eOrigin')

const run = promisify(execFile)

const repoRoot = resolve(import.meta.dirname, '../../../..')
const naplBin = process.env.NAPL_BIN ?? resolve(repoRoot, 'target/debug/napl')

const MISSING_BINARY =
  `the napl binary could not be run as "${naplBin}". Set NAPL_BIN to an absolute path to a built ` +
  'napl binary. This gate never skips: a reference index that has drifted from the envelope is ' +
  'the exact failure it exists to catch.'

interface EnvelopeSection {
  markdown: string
}

interface EnvelopeModule {
  name: string
  title: string
  markdown: string
  sections: EnvelopeSection[]
}

const escapeForName = (value: string): string => value.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

const carriesDocs = (module: EnvelopeModule): boolean =>
  module.markdown.trim().length > 0 || module.sections.some((section) => section.markdown.trim().length > 0)

const documentedModules = async (): Promise<EnvelopeModule[]> => {
  let envelope: string
  try {
    envelope = (await run(naplBin, ['q', '.', '--output=markdown'], {cwd: repoRoot, maxBuffer: 64 * 1024 * 1024}))
      .stdout
  } catch (error) {
    throw new Error(MISSING_BINARY, {cause: error})
  }
  return (JSON.parse(envelope) as {modules: EnvelopeModule[]}).modules.filter(carriesDocs)
}

let browser: Browser
let documented: EnvelopeModule[] = []

beforeAll(async () => {
  browser = await chromium.launch()
  documented = await documentedModules()
})

afterAll(async () => {
  await browser?.close()
})

const GOTO = 60_000
const MOUNT = 30_000

describe('the reference index and the docs envelope agree on what is documented', () => {
  it('has an envelope with documented modules to hold the index to', () => {
    expect(documented.length).toBeGreaterThan(0)
    expect(documented.map((module) => module.title)).not.toContain('')
  })

  it('shows one card per documented module, in the order the envelope serves them', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1000}})
    await page.goto(`${E2E_ORIGIN}/docs/reference`, {waitUntil: 'domcontentloaded', timeout: GOTO})

    await expect(page.getByRole('heading', {level: 1, name: 'Reference'})).toBeVisible({timeout: MOUNT})

    const cards = page
      .getByRole('article')
      .getByRole('link')
      .filter({has: page.getByRole('heading', {level: 3})})

    await expect(cards).toHaveCount(documented.length, {timeout: MOUNT})
    await expect(cards.getByRole('heading', {level: 3})).toHaveText(
      documented.map((module) => module.title),
      {timeout: MOUNT},
    )

    await page.close()
  })

  it('opens each documented module from its card and lands on that module page', async () => {
    for (const module of documented) {
      const page = await browser.newPage({viewport: {width: 1440, height: 1000}})
      await page.goto(`${E2E_ORIGIN}/docs/reference`, {waitUntil: 'domcontentloaded', timeout: GOTO})

      const card = page
        .getByRole('article')
        .getByRole('link')
        .filter({has: page.getByRole('heading', {level: 3, name: module.title})})
      await expect(card).toBeVisible({timeout: MOUNT})
      await card.click()

      await expect(page).toHaveURL(new RegExp(`/docs/reference/${escapeForName(module.name)}$`), {timeout: MOUNT})
      await expect(page.getByRole('heading', {level: 1, name: module.title})).toBeVisible({timeout: MOUNT})

      await page.close()
    }
  })
})
