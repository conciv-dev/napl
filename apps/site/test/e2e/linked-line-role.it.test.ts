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

const promptEditor = (page: Page): Locator => page.getByRole('region', {name: 'Prompt'}).getByRole('textbox')

const generatedEditor = (page: Page): Locator =>
  page.getByRole('region', {name: /Generated source|Machine reply/}).getByRole('textbox')

const treeFile = (page: Page, promptFile: string): Locator => page.getByRole('button', {name: promptFile})

const replayButton = (page: Page): Locator => page.getByRole('button', {name: 'Watch it generate'})

const attributionCard = (page: Page): Locator => page.getByRole('dialog', {name: 'Line trace'})

const TRACED_LINE_NAME = 'Linked line 3: pub fn compute_prompt_diff(prior_body: Option<&str>, body: &str) -> String {'

const linkedLine = (page: Page): Locator => page.getByRole('note', {name: /Linked line/})

const tracedLine = (page: Page): Locator => page.getByRole('note', {name: TRACED_LINE_NAME, exact: true})

const TRACED_SIGNATURE = /pub fn compute_prompt_diff/

const HOVER_ATTEMPT = 2_000
const HOVER_BUDGET = 30_000

const hoverTracedLine = async (page: Page): Promise<void> => {
  await expect(async () => {
    await page.mouse.move(0, 0)
    await generatedEditor(page).getByText(TRACED_SIGNATURE).hover()
    await expect(attributionCard(page)).toBeVisible({timeout: HOVER_ATTEMPT})
  }).toPass({timeout: HOVER_BUDGET})
}

const openSource = async (page: Page): Promise<void> => {
  await page.goto(`${E2E_ORIGIN}/source`, {waitUntil: 'domcontentloaded', timeout: 60_000})
  await expect(replayButton(page)).toBeVisible({timeout: 30_000})
  await expect(promptEditor(page)).toBeVisible({timeout: 30_000})
}

describe('linked-line accessible role', () => {
  it('exposes a traced source line as a queryable mark with an accessible name', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSource(page)
    await treeFile(page, 'gen_prompt_diff.napl').click()
    await expect(generatedEditor(page)).toContainText('compute_prompt_diff', {timeout: 15_000})

    await expect(linkedLine(page)).toHaveCount(0)

    await hoverTracedLine(page)

    await expect(tracedLine(page)).toBeVisible({timeout: 10_000})
    await expect(tracedLine(page)).toHaveAccessibleName(TRACED_LINE_NAME)
    await page.close()
  })
})
