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

const GOTO = 60_000
const MOUNT = 30_000
const SETTLE = 15_000

const runGen = (page: Page): Locator => page.getByRole('button', {name: /^Run gen on/}).first()
const playedTrail = (page: Page): Locator =>
  page.getByRole('list', {name: 'Commands played this session'}).getByRole('listitem')
const resetWorkspace = (page: Page): Locator => page.getByRole('button', {name: 'Reset workspace'})

const openHarness = async (page: Page): Promise<void> => {
  await page.goto(`${E2E_ORIGIN}/replay-harness`, {waitUntil: 'domcontentloaded', timeout: GOTO})
  await page
    .getByRole('heading', {name: 'A recorded state graph you can drive'})
    .waitFor({state: 'visible', timeout: MOUNT})
  await expect(runGen(page)).toBeEnabled({timeout: MOUNT})
}

describe('replay harness driving', () => {
  it('records a played command and its output, then Reset clears the session, and no run writes to the url', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1000}})
    await openHarness(page)
    const startUrl = page.url()
    await expect(playedTrail(page)).toHaveCount(0)

    await runGen(page).click()
    await expect(playedTrail(page)).toHaveCount(1)
    await page.getByText('gen: flagged reply').waitFor({state: 'visible', timeout: SETTLE})
    await expect(page).toHaveURL(startUrl)

    await resetWorkspace(page).click()
    await expect(playedTrail(page)).toHaveCount(0)
    await page.getByText(/Pick a command above/).waitFor({state: 'visible', timeout: SETTLE})
    await expect(page).toHaveURL(startUrl)
    await page.close()
  })
})
