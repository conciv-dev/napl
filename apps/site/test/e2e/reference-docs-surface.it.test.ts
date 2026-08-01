import {afterAll, beforeAll, describe, inject, it} from 'vitest'
import {expect} from 'playwright/test'
import {chromium, type Browser} from 'playwright'

const E2E_ORIGIN = inject('e2eOrigin')

let browser: Browser

beforeAll(async () => {
  browser = await chromium.launch()
})

afterAll(async () => {
  await browser?.close()
})

const GOTO = 60_000
const MOUNT = 30_000

describe('reference docs page', () => {
  it('renders the generated query module reference with its title and section heading', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await page.goto(`${E2E_ORIGIN}/docs/reference/query`, {waitUntil: 'domcontentloaded', timeout: GOTO})

    await expect(page.getByRole('heading', {level: 1, name: 'Querying the store'})).toBeVisible({timeout: MOUNT})
    await expect(page.getByRole('heading', {name: 'napl q'})).toBeVisible({timeout: MOUNT})

    await page.close()
  })
})

describe('reference granular hover', () => {
  it('lists both the narrow and whole-file sources for a hovered prose block, most specific first', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await page.goto(`${E2E_ORIGIN}/docs/reference/query`, {waitUntil: 'domcontentloaded', timeout: GOTO})
    await expect(page.getByRole('heading', {name: 'napl q'})).toBeVisible({timeout: MOUNT})
    await page.waitForLoadState('networkidle')

    const proseBlock = page.getByRole('button', {name: /same expression language, same flags/})
    await expect(proseBlock).toBeVisible({timeout: MOUNT})
    await proseBlock.hover()

    const popup = page.getByRole('dialog')
    await expect(popup).toBeVisible({timeout: 2_000})
    const sourceTitles = popup.getByText(/crates\/napl\/src\/query\.rs:/)
    await expect(sourceTitles).toHaveCount(2)
    await expect(sourceTitles.first()).toHaveText('crates/napl/src/query.rs:228-255')
    await expect(sourceTitles.last()).toHaveText('crates/napl/src/query.rs:1-483')

    await page.close()
  })
})

describe('docs search', () => {
  it('surfaces the query reference page for a search phrase unique to its prose and navigates there', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1000}})
    await page.goto(`${E2E_ORIGIN}/docs`, {waitUntil: 'domcontentloaded', timeout: GOTO})
    await page.getByRole('article').first().waitFor({state: 'visible', timeout: MOUNT})
    await page.waitForLoadState('networkidle')

    const searchTrigger = page.getByRole('button', {name: /search/i}).first()
    await searchTrigger.waitFor({state: 'visible', timeout: MOUNT})
    await searchTrigger.click()

    await page.keyboard.type('napl q is jq over the store')

    const searchDialog = page.getByRole('dialog')
    const result = searchDialog.getByRole('button', {name: /Docs Reference Querying the store/})
    await expect(result).toBeVisible({timeout: 10_000})

    await result.click()
    await expect(page).toHaveURL(/\/docs\/reference\/query$/, {timeout: MOUNT})
    await expect(page.getByRole('heading', {level: 1, name: 'Querying the store'})).toBeVisible({timeout: MOUNT})

    await page.close()
  })
})
