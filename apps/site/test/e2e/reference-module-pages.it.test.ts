import {afterAll, beforeAll, describe, inject, it} from 'vitest'
import {expect} from 'playwright/test'
import {chromium, type Browser, type Locator, type Page} from 'playwright'
import {isDark} from './theme-support'
import {documentedModules, exampleTitlesOf, sectionHeadingsOf, type EnvelopeModule} from './reference-envelope-support'

const E2E_ORIGIN = inject('e2eOrigin')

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

const article = (page: Page): Locator => page.getByRole('article')

const codeBlock = (page: Page, title: string): Locator => article(page).getByRole('figure').filter({hasText: title})

const openModule = async (name: string, colorScheme?: 'light' | 'dark'): Promise<{page: Page; status: number}> => {
  const page = await browser.newPage({viewport: {width: 1440, height: 1000}, colorScheme})
  const response = await page.goto(`${E2E_ORIGIN}/docs/reference/${name}`, {
    waitUntil: 'domcontentloaded',
    timeout: GOTO,
  })
  return {page, status: response?.status() ?? 0}
}

describe('every module the docs envelope documents has a reference page a reader can open', () => {
  it('has documented modules to hold the reference surface to', () => {
    expect(documented.length).toBeGreaterThan(0)
    expect(documented.map((module) => module.title)).not.toContain('')
  })

  it('serves each documented module under its own title and one-line description, with no page error', async () => {
    for (const module of documented) {
      const {page, status} = await openModule(module.name)

      expect(status).toBe(200)
      await expect(page.getByRole('heading', {level: 1, name: module.title})).toBeVisible({timeout: MOUNT})
      await expect(page.getByText(module.description, {exact: true})).toBeVisible({timeout: MOUNT})

      await page.close()
    }
  })

  it('lays each page out under the section headings its prompt authored', async () => {
    for (const module of documented) {
      const {page} = await openModule(module.name)
      await expect(page.getByRole('heading', {level: 1, name: module.title})).toBeVisible({timeout: MOUNT})

      for (const heading of sectionHeadingsOf(module)) {
        await expect(article(page).getByRole('heading', {level: 2, name: heading})).toBeVisible({timeout: MOUNT})
      }

      await page.close()
    }
  })
})

describe('the runnable examples a reference page shows a reader', () => {
  it('renders every authored example as a titled code block on its module page', async () => {
    for (const module of documented) {
      const titles = exampleTitlesOf(module)
      const {page} = await openModule(module.name)
      await expect(page.getByRole('heading', {level: 1, name: module.title})).toBeVisible({timeout: MOUNT})

      for (const title of titles) {
        await expect(codeBlock(page, title)).toBeVisible({timeout: MOUNT})
        await expect(codeBlock(page, title).getByRole('code')).toBeVisible({timeout: MOUNT})
      }

      await page.close()
    }
  })

  it('shows the command a reader would type inside the example titled for it', async () => {
    const {page} = await openModule('query')
    await expect(page.getByRole('heading', {level: 1, name: 'Querying the store'})).toBeVisible({timeout: MOUNT})

    const readTheHead = codeBlock(page, 'read the head')
    await expect(readTheHead).toBeVisible({timeout: MOUNT})
    await expect(readTheHead.getByText("napl q '.head'")).toBeVisible({timeout: MOUNT})

    await page.close()
  })
})

describe('a reader who flips the site theme on a reference page', () => {
  it('keeps the page they were reading, its headings and its examples through the flip', async () => {
    const {page} = await openModule('query', 'light')
    const heading = page.getByRole('heading', {level: 1, name: 'Querying the store'})
    await expect(heading).toBeVisible({timeout: MOUNT})
    expect(await isDark(page)).toBe(false)

    const toggle = page.getByRole('button', {name: 'Toggle theme'})
    await expect(toggle).toBeVisible({timeout: MOUNT})
    await toggle.click()

    await expect(heading).toBeVisible({timeout: MOUNT})
    await expect(article(page).getByRole('heading', {level: 2, name: 'The verb'})).toBeVisible({timeout: MOUNT})
    await expect(codeBlock(page, 'read the head')).toBeVisible({timeout: MOUNT})
    await expect(codeBlock(page, 'read the head').getByText("napl q '.head'")).toBeVisible({timeout: MOUNT})
    expect(await isDark(page)).toBe(true)

    await toggle.click()

    await expect(heading).toBeVisible({timeout: MOUNT})
    await expect(codeBlock(page, 'read the head')).toBeVisible({timeout: MOUNT})
    expect(await isDark(page)).toBe(false)

    await page.close()
  })

  it('reads the same reference page a dark-mode reader arrives with', async () => {
    const {page} = await openModule('query', 'dark')

    expect(await isDark(page)).toBe(true)
    await expect(page.getByRole('heading', {level: 1, name: 'Querying the store'})).toBeVisible({timeout: MOUNT})
    await expect(article(page).getByRole('heading', {level: 2, name: 'Docs as data'})).toBeVisible({timeout: MOUNT})
    await expect(codeBlock(page, 'the whole envelope')).toBeVisible({timeout: MOUNT})

    await page.close()
  })
})
