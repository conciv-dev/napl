import {afterAll, beforeAll, describe, inject, it} from 'vitest'
import {expect} from 'playwright/test'
import {chromium, type Browser, type Locator, type Page} from 'playwright'

const E2E_ORIGIN = inject('e2eOrigin')

let browser: Browser

beforeAll(async () => {
  browser = await chromium.launch()
})

afterAll(async () => {
  await browser?.close()
})

const layerToggle = (page: Page, name: string): Locator =>
  page.getByRole('group', {name: 'Document layers'}).getByRole('button', {name})

const docTab = (page: Page, name: string): Locator =>
  page.getByRole('group', {name: 'Choose a document'}).getByRole('button', {name})

const maplMarkers = (page: Page): Locator => page.getByRole('button', {name: /from the machine layer/})

describe('rendered doc layer URL state', () => {
  it('writes toggles to the url, restores them on reload, and carries them across documents', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await page.goto(`${E2E_ORIGIN}/rendered-doc?doc=hash`, {waitUntil: 'domcontentloaded', timeout: 60_000})
    await expect(page.getByRole('heading', {level: 1, name: 'hash'})).toBeVisible({timeout: 30_000})
    await page.waitForLoadState('networkidle')

    await expect(maplMarkers(page)).toHaveCount(5)

    await layerToggle(page, 'Machine notes').click()

    await expect(page).toHaveURL(/layers=adr/)
    await expect(layerToggle(page, 'Machine notes')).toHaveAttribute('aria-pressed', 'false')
    await expect(maplMarkers(page)).toHaveCount(0)

    await page.reload({waitUntil: 'domcontentloaded'})
    await expect(page.getByRole('heading', {level: 1, name: 'hash'})).toBeVisible({timeout: 30_000})
    await page.waitForLoadState('networkidle')
    await expect(page).toHaveURL(/layers=adr/)
    await expect(layerToggle(page, 'Machine notes')).toHaveAttribute('aria-pressed', 'false')
    await expect(maplMarkers(page)).toHaveCount(0)

    await docTab(page, 'greeting').click()

    await expect(page.getByRole('heading', {level: 1, name: 'greeting'})).toBeVisible({timeout: 30_000})
    await expect(page).toHaveURL(/doc=directive-demo/)
    await expect(page).toHaveURL(/layers=adr/)
    await expect(layerToggle(page, 'Machine notes')).toHaveAttribute('aria-pressed', 'false')

    await page.close()
  })
})
