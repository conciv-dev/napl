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

const INLINE_DRIFT_SUMMARY =
  'The worked examples were retimed after the last gen; the generated code still encodes the previous constants.'

const openDoc = async (page: Page, slug: string, headingName: string): Promise<void> => {
  await page.goto(`${E2E_ORIGIN}/rendered-doc?doc=${slug}`, {waitUntil: 'domcontentloaded', timeout: 60_000})
  await expect(page.getByRole('heading', {level: 1, name: headingName})).toBeVisible({timeout: 30_000})
  await page.waitForLoadState('networkidle')
}

const layerToggle = (page: Page, name: string): Locator =>
  page.getByRole('group', {name: 'Document layers'}).getByRole('button', {name})

const driftBanner = (page: Page): Locator => page.getByRole('status').filter({hasText: 'drifted'})

const inlineDrift = (page: Page): Locator => page.getByTitle(INLINE_DRIFT_SUMMARY)

describe('rendered doc drift layer', () => {
  it('marks prompt-side drift with both a banner and inline treatment, and clears both on toggle off', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openDoc(page, 'clock-fmt', 'clock_fmt')

    await expect(driftBanner(page)).toContainText('Prompt has drifted')
    await expect(driftBanner(page)).toContainText('The affected passages are marked')

    await expect(inlineDrift(page)).toBeVisible()
    await expect(inlineDrift(page)).toContainText('iso_from_millis(0) is exactly 1970-01-01T00:00:00.000Z')

    await layerToggle(page, 'Drift').click()

    await expect(driftBanner(page)).toHaveCount(0)
    await expect(inlineDrift(page)).toHaveCount(0)

    await page.close()
  })

  it('shows a banner only for code-side drift, with no inline treatment and no drift toggle', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openDoc(page, 'lsp-hover-render', 'lsp_hover_render')

    await expect(driftBanner(page)).toContainText('Output has drifted')
    await expect(layerToggle(page, 'Drift')).toHaveCount(0)
    await expect(inlineDrift(page)).toHaveCount(0)

    await page.close()
  })

  it('shows no drift affordances for a document that has not drifted', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openDoc(page, 'hash', 'hash')

    await expect(layerToggle(page, 'Attribution')).toBeVisible({timeout: 15_000})
    await expect(driftBanner(page)).toHaveCount(0)
    await expect(layerToggle(page, 'Drift')).toHaveCount(0)

    await page.close()
  })
})
