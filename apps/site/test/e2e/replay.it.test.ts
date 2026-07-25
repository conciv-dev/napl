import {platform} from 'node:os'
import {afterAll, beforeAll, describe, expect, inject, it} from 'vitest'
import {chromium, type Browser, type Locator, type Page} from 'playwright'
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

const FIXED_PROMPT = '---\nmodule: greeting\ntargets: [typescript]\n---\n# Greeting\n\nReturn Hello, <name>!\n'

const selectAll = platform() === 'darwin' ? 'Meta+a' : 'Control+a'

const editorOf = (page: Page): Locator => page.getByRole('textbox').first()

const openHarness = async (page: Page): Promise<void> => {
  await page.goto(`${E2E_ORIGIN}/replay-harness`, {waitUntil: 'domcontentloaded'})
  await page
    .getByRole('heading', {name: 'A recorded state graph you can drive'})
    .waitFor({state: 'visible', timeout: MOUNT})
  await editorOf(page).waitFor({state: 'visible', timeout: MOUNT})
}

const setPrompt = async (page: Page, content: string): Promise<void> => {
  const editor = editorOf(page)
  await editor.click()
  await page.keyboard.press(selectAll)
  await page.keyboard.insertText(content)
}

const runGen = (page: Page): Locator => page.getByRole('button', {name: 'Run gen on typescript'})
const completeBanner = (page: Page): Locator => page.getByText('Lesson complete')

describe('replay harness', () => {
  it('plays a recorded command and shows its recorded reply and generated files', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openHarness(page)
    await runGen(page).click()
    await page.getByText('Recorded reply').waitFor({state: 'visible', timeout: SETTLE})
    await page.getByText('gen: flagged reply').waitFor({state: 'visible', timeout: SETTLE})
    await page.getByText('Generated files').waitFor({state: 'visible', timeout: SETTLE})
    await page.close()
  })

  it('completes the replay-sequence only after the flagged run and the clean run in order', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openHarness(page)
    expect(await completeBanner(page).count()).toBe(0)

    await runGen(page).click()
    await page.getByText('gen: flagged reply').waitFor({state: 'visible', timeout: SETTLE})
    expect(await completeBanner(page).count()).toBe(0)

    await setPrompt(page, FIXED_PROMPT)
    await runGen(page).click()
    await completeBanner(page).waitFor({state: 'visible', timeout: SETTLE})
    await page.close()
  })

  it('does not complete the sequence on a direct jump to the terminal state', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openHarness(page)
    await setPrompt(page, FIXED_PROMPT)
    await runGen(page).click()
    await page.getByText('gen: clean reply').waitFor({state: 'visible', timeout: SETTLE})
    expect(await completeBanner(page).count()).toBe(0)
    await page
      .getByRole('listitem')
      .filter({hasText: 'Reach the clean generated state'})
      .waitFor({state: 'visible', timeout: SETTLE})
    await page.close()
  })

  it('invalidates the reached node live when the workspace is edited', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openHarness(page)
    await runGen(page).click()
    await page.getByText('gen: flagged reply').waitFor({state: 'visible', timeout: SETTLE})
    await setPrompt(page, FIXED_PROMPT)
    await runGen(page).click()
    await completeBanner(page).waitFor({state: 'visible', timeout: SETTLE})

    await setPrompt(page, `${FIXED_PROMPT}\nchanged by hand\n`)
    await expect.poll(() => completeBanner(page).count(), {timeout: SETTLE}).toBe(0)
    await page.close()
  })

  it('shows a neutral no-match notice naming the diverging file on an unrecorded state', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openHarness(page)
    await setPrompt(page, 'totally different prompt text\n')
    await runGen(page).click()
    await page.getByText('No recorded run for this state').waitFor({state: 'visible', timeout: SETTLE})
    await page
      .getByRole('listitem')
      .filter({hasText: 'greeting.napl'})
      .first()
      .waitFor({state: 'visible', timeout: SETTLE})
    expect(await completeBanner(page).count()).toBe(0)
    await page.close()
  })
})
