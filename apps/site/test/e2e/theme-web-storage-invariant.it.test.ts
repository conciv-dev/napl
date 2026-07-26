import {afterAll, beforeAll, describe, inject, it} from 'vitest'
import {expect} from 'playwright/test'
import {chromium, type Browser} from 'playwright'
import {applicationStorageKeys, readStorage} from './theme-support'

const E2E_ORIGIN = inject('e2eOrigin')

let browser: Browser

beforeAll(async () => {
  browser = await chromium.launch()
})

afterAll(async () => {
  await browser?.close()
})

describe('leaves no theme preference in web storage across the docs and tutorial surface', () => {
  it('keeps theme data out of web storage after exercising docs search and opening a lesson', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1000}})

    await page.goto(`${E2E_ORIGIN}/docs`, {waitUntil: 'domcontentloaded', timeout: 60_000})
    await page.getByRole('article').first().waitFor({state: 'visible', timeout: 30_000})

    const searchTrigger = page.getByRole('button', {name: /search/i}).first()
    await searchTrigger.waitFor({state: 'visible', timeout: 30_000})
    await searchTrigger.click()
    await page.keyboard.type('prompt')
    await page.keyboard.press('Escape')

    await page.goto(`${E2E_ORIGIN}/tutorial/frontmatter`, {waitUntil: 'domcontentloaded', timeout: 60_000})
    await page.getByRole('heading', {name: 'Make it parse'}).waitFor({state: 'visible', timeout: 30_000})

    const storage = await readStorage(page)
    expect(applicationStorageKeys(storage)).toEqual([])

    await page.close()
  })
})
