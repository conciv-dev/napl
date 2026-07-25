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

const editorOf = (page: Page): Locator => page.getByRole('textbox').first()

const openHarness = async (page: Page): Promise<void> => {
  await page.goto(`${E2E_ORIGIN}/replay-harness`, {waitUntil: 'domcontentloaded'})
  await page
    .getByRole('heading', {name: 'A recorded state graph you can drive'})
    .waitFor({state: 'visible', timeout: MOUNT})
  await editorOf(page).waitFor({state: 'visible', timeout: MOUNT})
}

const runGen = (page: Page): Locator => page.getByRole('button', {name: 'Run gen on typescript'})
const generatedView = (page: Page): Locator => page.getByRole('tab', {name: /src\/greeting\.ts/})
const promptView = (page: Page): Locator => page.getByRole('tab', {name: /greeting\.napl/})
const deleteGenerated = (page: Page): Locator => page.getByRole('button', {name: 'Delete src/greeting.ts'})
const playedCommands = (page: Page): Locator =>
  page.getByRole('list', {name: 'Commands played this session'}).getByRole('listitem')

const openTraceCard = async (page: Page): Promise<void> => {
  const sentence = editorOf(page).getByText('Say hi.').first()
  await sentence.waitFor({state: 'visible', timeout: SETTLE})
  await sentence.hover({position: {x: 12, y: 8}})
  await page.getByRole('dialog', {name: 'Line trace'}).waitFor({state: 'visible', timeout: SETTLE})
}

const clickTraceJump = async (page: Page): Promise<void> => {
  const button = page.getByRole('button', {name: /Go to src\/greeting\.ts/}).first()
  await button.waitFor({state: 'visible', timeout: SETTLE})
  await button.click()
  await expect.poll(() => generatedView(page).getAttribute('aria-selected'), {timeout: SETTLE}).toBe('true')
}

describe('replay harness deletion journey', () => {
  it('deletes a generated file so it disappears, then regenerates it on the next recorded run', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openHarness(page)

    await runGen(page).click()
    await page.getByText('gen: flagged reply').waitFor({state: 'visible', timeout: SETTLE})
    await generatedView(page).waitFor({state: 'visible', timeout: SETTLE})

    await deleteGenerated(page).click()
    await expect.poll(() => generatedView(page).count(), {timeout: SETTLE}).toBe(0)
    expect(await deleteGenerated(page).count()).toBe(0)

    await runGen(page).click()
    await page.getByText('gen: flagged reply').waitFor({state: 'visible', timeout: SETTLE})
    await generatedView(page).waitFor({state: 'visible', timeout: SETTLE})

    await expect
      .poll(
        () =>
          playedCommands(page)
            .allTextContents()
            .then((items) => items.map((item) => item.trim())),
        {
          timeout: SETTLE,
        },
      )
      .toEqual(['1. gen', '2. gen'])
    await page.close()
  })
})

describe('replay harness selection surface', () => {
  it('selects a generated range and reports the prompt sentence it traces to', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1200}})
    await openHarness(page)

    await runGen(page).click()
    await page.getByText('gen: flagged reply').waitFor({state: 'visible', timeout: SETTLE})

    await openTraceCard(page)
    await clickTraceJump(page)

    await page
      .getByText('This generated range traces to the prompt sentence you selected.')
      .waitFor({state: 'visible', timeout: SETTLE})
    await page.close()
  })

  it('clears the selection trace when the prompt is edited off the recorded state', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1200}})
    await openHarness(page)

    await runGen(page).click()
    await page.getByText('gen: flagged reply').waitFor({state: 'visible', timeout: SETTLE})

    await openTraceCard(page)
    await clickTraceJump(page)

    const trace = page.getByText('This generated range traces to the prompt sentence you selected.')
    await trace.waitFor({state: 'visible', timeout: SETTLE})

    await promptView(page).click()
    const editor = editorOf(page)
    await editor.click()
    await page.keyboard.press('End')
    await page.keyboard.type(' edited')
    await expect.poll(() => trace.count(), {timeout: SETTLE}).toBe(0)
    await page.close()
  })
})
