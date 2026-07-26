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

const maplMarkers = (page: Page): Locator => page.getByRole('button', {name: /from the machine layer/})

describe('rendered doc machine notes layer', () => {
  it('renders a marker per machine-layer entry and opens the entry text on click', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openDoc(page, 'lsp-hover-render', 'lsp_hover_render')

    await expect(layerToggle(page, 'Machine notes')).toBeVisible({timeout: 15_000})
    await expect(maplMarkers(page)).toHaveCount(10)

    const noteMarker = page.getByRole('button', {name: 'Note from the machine layer, prompt lines 43 to 48'})
    await expect(noteMarker).toBeVisible()
    await noteMarker.click()

    await expect(page.getByText('The line budget is described twice', {exact: false})).toBeVisible({timeout: 10_000})

    await page.close()
  })

  it('hides every marker when the machine-notes layer is toggled off', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openDoc(page, 'lsp-hover-render', 'lsp_hover_render')

    await expect(maplMarkers(page)).toHaveCount(10)
    await layerToggle(page, 'Machine notes').click()
    await expect(maplMarkers(page)).toHaveCount(0)

    await page.close()
  })

  it('offers no machine-notes toggle for a document whose machine layer is absent', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openDoc(page, 'clock-fmt', 'clock_fmt')

    await expect(layerToggle(page, 'Attribution')).toBeVisible({timeout: 15_000})
    await expect(layerToggle(page, 'Machine notes')).toHaveCount(0)
    await expect(maplMarkers(page)).toHaveCount(0)

    await page.close()
  })
})
