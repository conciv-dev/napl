import {afterAll, beforeAll, describe, expect, it} from 'vitest'
import {chromium, type Browser, type Locator, type Page} from 'playwright'
import {E2E_ORIGIN} from './global-setup'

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

const coloredTokenCount = (region: Locator): Promise<number> =>
  region.evaluate(
    (root) =>
      Array.from(root.querySelectorAll('span')).filter((span) => {
        const color = getComputedStyle(span).color
        return color !== '' && color !== 'rgb(0, 0, 0)'
      }).length,
  )

const openSelfhost = async (page: Page): Promise<void> => {
  await page.goto(`${E2E_ORIGIN}/selfhost`, {waitUntil: 'domcontentloaded', timeout: 60_000})
  await replayButton(page).waitFor({state: 'visible', timeout: 30_000})
  await promptEditor(page).waitFor({state: 'visible', timeout: 30_000})
}

describe('/selfhost workbench interactions', () => {
  it('expands and collapses a tree folder', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSelfhost(page)
    const file = treeFile(page, 'scanner.napl')
    await expect.poll(() => file.isVisible(), {timeout: 15_000}).toBe(true)
    const folder = page.getByRole('button', {name: /core\//})
    await folder.click()
    await expect.poll(() => file.isVisible()).toBe(false)
    await folder.click()
    await expect.poll(() => file.isVisible()).toBe(true)
    await page.close()
  })

  it('switches the editor content when a file is clicked', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSelfhost(page)
    await treeFile(page, 'gen_prompt_diff.napl').click()
    await moduleHeading(page, 'gen_prompt_diff').waitFor({state: 'visible', timeout: 15_000})
    await expect.poll(() => promptEditor(page).textContent(), {timeout: 15_000}).toContain('gen_prompt_diff')
    await page.close()
  })

  it('resizes panels by dragging the divider', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSelfhost(page)
    const divider = page.getByRole('separator', {name: 'Resize prompt and generated source'})
    const before = await divider.boundingBox()
    expect(before).not.toBeNull()
    const midX = before!.x + before!.width / 2
    const midY = before!.y + before!.height / 2
    await page.mouse.move(midX, midY)
    await page.mouse.down()
    await page.mouse.move(midX + 160, midY, {steps: 12})
    await page.mouse.up()
    await expect
      .poll(async () => (await divider.boundingBox())?.x ?? 0, {timeout: 10_000})
      .toBeGreaterThan(before!.x + 40)
    await page.close()
  })

  it('runs the replay and lands generated code in the UI', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSelfhost(page)
    await treeFile(page, 'gen_prompt_diff.napl').click()
    await moduleHeading(page, 'gen_prompt_diff').waitFor({state: 'visible', timeout: 15_000})
    const replay = replayButton(page)
    await expect.poll(() => replay.isEnabled(), {timeout: 15_000}).toBe(true)
    await replay.click()
    await expect.poll(() => generatedEditor(page).textContent(), {timeout: 20_000}).toContain('compute_prompt_diff')
    await page.close()
  })

  it('shows an interactive attribution tooltip with jump when hovering a generated line', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSelfhost(page)
    await treeFile(page, 'gen_prompt_diff.napl').click()
    await expect.poll(() => generatedEditor(page).textContent(), {timeout: 15_000}).toContain('compute_prompt_diff')
    await generatedEditor(page)
      .getByText(/compute_prompt_diff/)
      .first()
      .hover()
    await attributionCard(page).waitFor({state: 'visible', timeout: 10_000})
    const jump = page.getByRole('button', {name: /Go to/})
    await jump.first().waitFor({state: 'visible', timeout: 10_000})
    await jump.first().click()
    await page.close()
  })

  it('never scrolls the page horizontally at 1440 and 900', async () => {
    for (const width of [1440, 900]) {
      const page = await browser.newPage({viewport: {width, height: 860}})
      await openSelfhost(page)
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
    await openSelfhost(page)
    await treeFile(page, 'body_lines.napl').click()
    await moduleHeading(page, 'body_lines').waitFor({state: 'visible', timeout: 15_000})
    const maplTab = page.getByRole('button', {name: /\.mapl$/}).first()
    await maplTab.waitFor({state: 'visible', timeout: 15_000})
    await maplTab.click()
    await expect.poll(() => generatedEditor(page).textContent(), {timeout: 15_000}).toContain('kind')
    const content = await generatedEditor(page).textContent()
    expect(content).toContain('entries')
    await page.close()
  })

  it('keeps the attribution tooltip open when the pointer moves into it, then jumps', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSelfhost(page)
    await treeFile(page, 'gen_prompt_diff.napl').click()
    await expect.poll(() => generatedEditor(page).textContent(), {timeout: 15_000}).toContain('compute_prompt_diff')
    await generatedEditor(page)
      .getByText(/compute_prompt_diff/)
      .first()
      .hover()
    const card = attributionCard(page)
    await card.waitFor({state: 'visible', timeout: 10_000})
    const box = await card.boundingBox()
    expect(box).not.toBeNull()
    await page.mouse.move(box!.x + box!.width / 2, box!.y + box!.height / 2, {steps: 8})
    const jump = page.getByRole('button', {name: /Go to/})
    await jump.first().waitFor({state: 'visible', timeout: 5_000})
    await jump.first().click()
    await page.close()
  })

  it('renders the attribution tooltip below the pane header, never overlapping it', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSelfhost(page)
    await treeFile(page, 'gen_prompt_diff.napl').click()
    const editor = generatedEditor(page)
    await expect.poll(() => editor.textContent(), {timeout: 15_000}).toContain('compute_prompt_diff')
    await editor
      .getByText(/compute_prompt_diff/)
      .first()
      .hover()
    const card = attributionCard(page)
    await card.waitFor({state: 'visible', timeout: 10_000})
    const cardBox = await card.boundingBox()
    const editorBox = await editor.boundingBox()
    expect(cardBox).not.toBeNull()
    expect(editorBox).not.toBeNull()
    expect(cardBox!.y).toBeGreaterThanOrEqual(editorBox!.y - 2)
    await page.close()
  })

  it('keeps the workbench within the viewport (no page vertical scroll)', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openSelfhost(page)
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
      const page = await browser.newPage({viewport: {width: 1440, height: 900}})
      await page.addInitScript((value) => {
        window.localStorage.setItem('theme', value)
      }, theme)
      await openSelfhost(page)
      const isDark = await page.evaluate(() => document.documentElement.classList.contains('dark'))
      expect(isDark).toBe(expectDark)
      await expect.poll(() => coloredTokenCount(promptEditor(page)), {timeout: 15_000}).toBeGreaterThan(0)
      await page.close()
    }
  })
})
