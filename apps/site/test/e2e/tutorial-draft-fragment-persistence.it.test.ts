import {platform} from 'node:os'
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

const MOUNT = 15_000
const SETTLE = 8_000

const selectAll = platform() === 'darwin' ? 'Meta+a' : 'Control+a'

const editorOf = (page: Page): Locator => page.getByRole('textbox').first()

const openLesson = async (page: Page, lessonId: string, title: string): Promise<void> => {
  await page.goto(`${E2E_ORIGIN}/tutorial/${lessonId}`, {waitUntil: 'domcontentloaded'})
  await page.getByRole('heading', {name: title}).waitFor({state: 'visible', timeout: MOUNT})
  await editorOf(page).waitFor({state: 'visible', timeout: MOUNT})
}

const rewritePrompt = async (page: Page, content: string): Promise<void> => {
  const editor = editorOf(page)
  await editor.click()
  await page.keyboard.press(selectAll)
  await page.keyboard.insertText(content)
}

describe('tutorial lesson draft persists through the url fragment', () => {
  it('restores an edited draft after navigating away and returning by url, writing nothing to web storage', async () => {
    const marker = 'persist-marker-7f3a2b'
    const draft = `---\nmodule: sketch ${marker}\n# incomplete on purpose so this stays a work-in-progress draft\n`

    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openLesson(page, 'the-body-is-the-spec', 'The body is the spec')

    expect(new URL(page.url()).hash).toBe('')
    await expect(editorOf(page)).not.toContainText(marker)

    await rewritePrompt(page, draft)

    await expect(page).toHaveURL(/#draft\//, {timeout: SETTLE})
    await expect(editorOf(page)).toContainText(marker)

    const restoredUrl = page.url()
    const draftFragment = new URL(restoredUrl).hash

    const afterEdit = await readStorage(page)
    expect(applicationStorageKeys(afterEdit)).toEqual([])

    await openLesson(page, 'name-your-module', 'Name your module')
    await expect(editorOf(page)).not.toContainText(marker)
    expect(new URL(page.url()).hash).not.toBe(draftFragment)

    await page.goto(restoredUrl, {waitUntil: 'domcontentloaded'})
    await page.getByRole('heading', {name: 'The body is the spec'}).waitFor({state: 'visible', timeout: MOUNT})
    await expect(editorOf(page)).toContainText(marker)
    expect(new URL(page.url()).hash).toBe(draftFragment)

    const afterReturn = await readStorage(page)
    expect(applicationStorageKeys(afterReturn)).toEqual([])

    await page.close()
  })
})
