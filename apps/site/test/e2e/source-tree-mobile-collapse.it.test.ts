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

const treeFile = (page: Page, promptFile: string): Locator =>
  page.getByRole('button', {name: promptFile, exact: true})

const openSource = async (page: Page): Promise<void> => {
  await page.goto(`${E2E_ORIGIN}/source`, {waitUntil: 'domcontentloaded', timeout: 60_000})
  await expect(treeFile(page, 'scanner.napl')).toBeVisible({timeout: 30_000})
}

describe('source module tree mobile collapse', () => {
  it('collapses tree file rows to an icon rail at 375 while keeping accessible names', async () => {
    const page = await browser.newPage({viewport: {width: 375, height: 812}})
    await openSource(page)
    const file = treeFile(page, 'scanner.napl')
    await expect(file).toBeVisible({timeout: 15_000})
    await expect(file.getByText('scanner.napl')).toBeHidden()
    const folder = page.getByRole('button', {name: /core\//})
    await expect(folder).toBeVisible()
    await page.close()
  })

  it('shows tree file labels at 1440', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSource(page)
    const file = treeFile(page, 'scanner.napl')
    await expect(file.getByText('scanner.napl')).toBeVisible({timeout: 15_000})
    await page.close()
  })
})
