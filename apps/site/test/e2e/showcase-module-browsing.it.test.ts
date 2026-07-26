import {afterAll, beforeAll, describe, inject, it} from 'vitest'
import {expect} from 'playwright/test'
import {chromium, type Browser, type Locator, type Page} from 'playwright'
import {applicationStorageKeys, readStorage} from './theme-support'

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

const promptEditor = (page: Page): Locator => page.getByRole('region', {name: 'Prompt'}).getByRole('textbox')
const treeFile = (page: Page, promptFile: string): Locator => page.getByRole('button', {name: promptFile})
const moduleHeading = (page: Page, name: string): Locator => page.getByRole('heading', {name, exact: true})

const openSource = async (page: Page): Promise<void> => {
  await page.goto(`${E2E_ORIGIN}/source`, {waitUntil: 'domcontentloaded', timeout: GOTO})
  await promptEditor(page).waitFor({state: 'visible', timeout: MOUNT})
}

describe('source showcase module browsing', () => {
  it('reflects the selected module in the heading, editor, and url and restores it on reload', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSource(page)
    await expect(page).toHaveURL((url) => url.searchParams.get('module') === null)

    await treeFile(page, 'gen_prompt_diff.napl').click()
    await moduleHeading(page, 'gen_prompt_diff').waitFor({state: 'visible', timeout: MOUNT})
    await expect(promptEditor(page)).toContainText('gen_prompt_diff', {timeout: SETTLE})
    await expect(page).toHaveURL(/[?&]module=gen_prompt_diff\b/)
    await expect(treeFile(page, 'gen_prompt_diff.napl')).toHaveAttribute('aria-current', 'true')

    await page.reload({waitUntil: 'domcontentloaded'})
    await moduleHeading(page, 'gen_prompt_diff').waitFor({state: 'visible', timeout: MOUNT})
    await expect(page).toHaveURL(/[?&]module=gen_prompt_diff\b/)

    await treeFile(page, 'body_lines.napl').click()
    await moduleHeading(page, 'body_lines').waitFor({state: 'visible', timeout: MOUNT})
    await expect(page).toHaveURL((url) => url.searchParams.get('module') === null)
    await page.close()
  })

  it('keeps a dismissed hint dismissed after reload without writing to web storage', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSource(page)

    const dismiss = page.getByRole('button', {name: 'Dismiss hint'})
    await dismiss.waitFor({state: 'visible', timeout: MOUNT})
    await dismiss.click()
    await expect(dismiss).toHaveCount(0)

    await page.reload({waitUntil: 'domcontentloaded'})
    await promptEditor(page).waitFor({state: 'visible', timeout: MOUNT})
    await expect(page.getByRole('button', {name: 'Dismiss hint'})).toHaveCount(0)

    const storage = await readStorage(page)
    expect(applicationStorageKeys(storage)).toEqual([])
    await page.close()
  })
})
