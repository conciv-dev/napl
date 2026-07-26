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

const openDoc = async (page: Page, slug: string): Promise<void> => {
  await page.goto(`${E2E_ORIGIN}/rendered-doc?doc=${slug}`, {waitUntil: 'domcontentloaded', timeout: 60_000})
  await expect(page.getByRole('heading', {level: 1, name: 'hash'})).toBeVisible({timeout: 30_000})
  await page.waitForLoadState('networkidle')
}

const layerToggle = (page: Page, name: string): Locator =>
  page.getByRole('group', {name: 'Document layers'}).getByRole('button', {name})

describe('rendered doc attribution layer', () => {
  it('reveals the generated regions a hovered sentence owns and coarsens a shared-line pair into one group', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openDoc(page, 'hash')

    await expect(layerToggle(page, 'Attribution')).toBeVisible({timeout: 15_000})

    const sentenceGroup = page.getByText('This module computes a stable content hash', {exact: false})
    await expect(sentenceGroup).toBeVisible()
    await expect(sentenceGroup).toContainText('no dependencies on other project modules')

    await sentenceGroup.hover()

    await expect(page.getByText(/generated regions/i)).toBeVisible({timeout: 10_000})
    await expect(page.getByText('hash/src/lib.rs:1-10 (gen 243)')).toBeVisible()

    await page.close()
  })

  it('drops the hover affordance when the attribution layer is toggled off', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openDoc(page, 'hash')

    await layerToggle(page, 'Attribution').click()

    const sentence = page.getByText('This module computes a stable content hash', {exact: false})
    await sentence.hover()
    await expect(page.getByText(/generated regions/i)).toHaveCount(0)

    await page.close()
  })
})
