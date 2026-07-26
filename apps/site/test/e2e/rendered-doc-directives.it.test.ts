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

const openDoc = async (page: Page, slug: string, headingName: string): Promise<void> => {
  await page.goto(`${E2E_ORIGIN}/rendered-doc?doc=${slug}`, {waitUntil: 'domcontentloaded', timeout: 60_000})
  await expect(page.getByRole('heading', {level: 1, name: headingName})).toBeVisible({timeout: 30_000})
  await page.waitForLoadState('networkidle')
}

const layerToggle = (page: Page, name: string): Locator =>
  page.getByRole('group', {name: 'Document layers'}).getByRole('button', {name})

const directiveChips = (page: Page): Locator => page.getByRole('region', {name: 'directive, test'})

const directiveSources = (page: Page): Locator => page.getByRole('region', {name: 'directive source'})

describe('rendered doc directives layer', () => {
  it('renders each recognised directive as a named chip rather than literal prose', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openDoc(page, 'directive-demo', 'greeting')

    await expect(layerToggle(page, 'Directives')).toBeVisible({timeout: 15_000})
    await expect(directiveChips(page)).toHaveCount(2)
    await expect(directiveSources(page)).toHaveCount(0)
    await expect(directiveChips(page).first()).toContainText('directive')

    await page.close()
  })

  it('falls back to the literal ::: source when the directives layer is toggled off', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openDoc(page, 'directive-demo', 'greeting')

    await layerToggle(page, 'Directives').click()

    await expect(directiveChips(page)).toHaveCount(0)
    await expect(directiveSources(page)).toHaveCount(2)
    await expect(directiveSources(page).first()).toContainText('::: test')

    await page.close()
  })

  it('never shows directive affordances for an astVersion-1 document', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openDoc(page, 'hash', 'hash')

    await expect(layerToggle(page, 'Attribution')).toBeVisible({timeout: 15_000})
    await expect(layerToggle(page, 'Directives')).toHaveCount(0)
    await expect(directiveChips(page)).toHaveCount(0)
    await expect(directiveSources(page)).toHaveCount(0)

    await page.close()
  })
})
