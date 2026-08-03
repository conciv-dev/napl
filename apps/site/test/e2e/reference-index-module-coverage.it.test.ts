import {afterAll, beforeAll, describe, inject, it} from 'vitest'
import {expect} from 'playwright/test'
import {chromium, type Browser} from 'playwright'
import {documentedModules, escapeForName, undocumentedModules, type EnvelopeModule} from './reference-envelope-support'

const E2E_ORIGIN = inject('e2eOrigin')

let browser: Browser
let documented: EnvelopeModule[] = []
let absent: string[] = []

 
 
 
const NEVER_DOCUMENTED = 'not_a_module'

beforeAll(async () => {
  browser = await chromium.launch()
  documented = await documentedModules()
  absent = [...(await undocumentedModules()).map((module) => module.name), NEVER_DOCUMENTED]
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

describe('a name the envelope does not document is never offered as a reference page', () => {
  it('holds the index to names no documented module answers to', () => {
    expect(absent.length).toBeGreaterThan(0)
    expect(absent).not.toContain('')
    for (const name of absent) expect(documented.map((module) => module.name)).not.toContain(name)
  })

  it('gives such a name no card on the index, under that name or any title', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1000}})
    await page.goto(`${E2E_ORIGIN}/docs/reference`, {waitUntil: 'domcontentloaded', timeout: GOTO})

    await expect(page.getByRole('heading', {level: 1, name: 'Reference'})).toBeVisible({timeout: MOUNT})

    const cardTitles = page
      .getByRole('article')
      .getByRole('link')
      .filter({has: page.getByRole('heading', {level: 3})})
      .getByRole('heading', {level: 3})

    for (const name of absent) {
      await expect(cardTitles.filter({hasText: new RegExp(`^${escapeForName(name)}$`)})).toHaveCount(0, {
        timeout: MOUNT,
      })
    }

    await page.close()
  })

  it('answers a reader who guesses an undocumented reference url with a not-found page', async () => {
    for (const name of absent) {
      const page = await browser.newPage({viewport: {width: 1440, height: 1000}})
      const response = await page.goto(`${E2E_ORIGIN}/docs/reference/${name}`, {
        waitUntil: 'domcontentloaded',
        timeout: GOTO,
      })

      expect(response?.status()).toBe(404)
      await expect(page.getByText('Page Not Found')).toBeVisible({timeout: MOUNT})

      await page.close()
    }
  })
})
