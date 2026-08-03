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

const moduleHeading = (page: Page, name: string): Locator => page.getByRole('heading', {name, exact: true})

const attributionCard = (page: Page): Locator => page.getByRole('dialog', {name: 'Line trace'})

const jumpButton = (page: Page): Locator => attributionCard(page).getByRole('button', {name: /^Go to /})

const generatedPaneHeader = (page: Page): Locator => page.getByText('Generated', {exact: true})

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

const coloredTokenCount = (region: Locator): Promise<number> =>
  region.evaluate(
    (root) =>
      Array.from(root.querySelectorAll('span')).filter((span) => {
        const color = getComputedStyle(span).color
        return color !== '' && color !== 'rgb(0, 0, 0)'
      }).length,
  )

const openSource = async (page: Page): Promise<void> => {
  await page.goto(`${E2E_ORIGIN}/source`, {waitUntil: 'domcontentloaded', timeout: 60_000})
  await expect(replayButton(page)).toBeVisible({timeout: 30_000})
  await expect(promptEditor(page)).toBeVisible({timeout: 30_000})
}

describe('/source workbench interactions', () => {
  it('expands and collapses a tree folder', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSource(page)
    const file = treeFile(page, 'scanner.napl')
    await expect(file).toBeVisible({timeout: 15_000})
    const folder = page.getByRole('button', {name: /core\//})
    await folder.click()
    await expect(file).toBeHidden()
    await folder.click()
    await expect(file).toBeVisible()
    await page.close()
  })

  it('switches the editor content when a file is clicked', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSource(page)
    await treeFile(page, 'gen_prompt_diff.napl').click()
    await expect(moduleHeading(page, 'gen_prompt_diff')).toBeVisible({timeout: 15_000})
    await expect(promptEditor(page)).toContainText('gen_prompt_diff', {timeout: 15_000})
    await page.close()
  })

  it('lets a keyboard user widen, narrow, and collapse the prompt pane from the divider', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSource(page)
    const divider = page.getByRole('separator', {name: 'Resize prompt and generated source'})
    await expect(divider).toHaveAttribute('aria-valuenow', '52', {timeout: 15_000})
    await divider.focus()
    await page.keyboard.press('ArrowRight')
    await page.keyboard.press('ArrowRight')
    await expect(divider).toHaveAttribute('aria-valuenow', '62', {timeout: 10_000})
    await page.keyboard.press('ArrowLeft')
    await expect(divider).toHaveAttribute('aria-valuenow', '57', {timeout: 10_000})
    await page.keyboard.press('Home')
    await expect(divider).toHaveAttribute('aria-valuenow', '28', {timeout: 10_000})
    await expect(promptEditor(page)).toBeVisible()
    await expect(generatedPaneHeader(page)).toBeVisible()
    await page.close()
  })

  it('runs the replay and lands generated code in the UI', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSource(page)
    await treeFile(page, 'gen_prompt_diff.napl').click()
    await expect(moduleHeading(page, 'gen_prompt_diff')).toBeVisible({timeout: 15_000})
    const replay = replayButton(page)
    await expect(replay).toBeEnabled({timeout: 15_000})
    await replay.click()
    await expect(generatedEditor(page)).toContainText('compute_prompt_diff', {timeout: 20_000})
    await page.close()
  })

  it('shows an interactive attribution tooltip with jump when hovering a generated line', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSource(page)
    await treeFile(page, 'gen_prompt_diff.napl').click()
    await expect(generatedEditor(page)).toContainText('compute_prompt_diff', {timeout: 15_000})
    await hoverTracedLine(page)
    await expect(jumpButton(page)).toBeVisible({timeout: 10_000})
    await jumpButton(page).click()
    await page.close()
  })

  it('never scrolls the page horizontally at 1440 and 900', async () => {
    for (const width of [1440, 900]) {
      const page = await browser.newPage({viewport: {width, height: 860}})
      await openSource(page)
      const overflow = await page.evaluate(() => {
        const el = document.scrollingElement ?? document.documentElement
        return el.scrollWidth - el.clientWidth
      })
      expect(overflow).toBeLessThanOrEqual(2)
      await page.close()
    }
  })

  it('opens the machine-layer .mapl file with mapl highlighting', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSource(page)
    await treeFile(page, 'body_lines.napl').click()
    await expect(moduleHeading(page, 'body_lines')).toBeVisible({timeout: 15_000})
    const maplTab = page.getByRole('button', {name: /\.mapl$/}).first()
    await expect(maplTab).toBeVisible({timeout: 15_000})
    await maplTab.click()
    await expect(generatedEditor(page)).toContainText('kind', {timeout: 15_000})
    await expect(generatedEditor(page)).toContainText('entries')
    await page.close()
  })

  it('keeps the attribution tooltip open when the pointer moves into it, then jumps', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSource(page)
    await treeFile(page, 'gen_prompt_diff.napl').click()
    await expect(generatedEditor(page)).toContainText('compute_prompt_diff', {timeout: 15_000})
    await hoverTracedLine(page)
    const card = attributionCard(page)
    await card.hover()
    await expect(card).toBeVisible()
    await expect(jumpButton(page)).toBeVisible({timeout: 5_000})
    await jumpButton(page).click()
    await page.close()
  })

  it('leaves the generated pane header readable while the attribution tooltip is open', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSource(page)
    await treeFile(page, 'gen_prompt_diff.napl').click()
    await expect(generatedEditor(page)).toContainText('compute_prompt_diff', {timeout: 15_000})
    await hoverTracedLine(page)
    await expect(generatedPaneHeader(page)).toBeVisible()
    await expect(jumpButton(page)).toBeVisible({timeout: 10_000})
    await jumpButton(page).click()
    await page.close()
  })

  it('keeps the workbench within the viewport (no page vertical scroll)', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSource(page)
    const overflow = await page.evaluate(() => {
      const el = document.scrollingElement ?? document.documentElement
      return el.scrollHeight - el.clientHeight
    })
    expect(overflow).toBeLessThanOrEqual(4)
    await page.close()
  })

  it('renders editor tokens in both themes', async () => {
    for (const [theme, expectDark] of [
      ['dark', true],
      ['light', false],
    ] as const) {
      const page = await browser.newPage({viewport: {width: 1440, height: 900}, colorScheme: theme})
      await openSource(page)
      const isDark = await page.evaluate(() => document.documentElement.classList.contains('dark'))
      expect(isDark).toBe(expectDark)
      await expect.poll(() => coloredTokenCount(promptEditor(page)), {timeout: 15_000}).toBeGreaterThan(0)
      await page.close()
    }
  })
})
