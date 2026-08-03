import {platform} from 'node:os'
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
const selectAll = platform() === 'darwin' ? 'Meta+a' : 'Control+a'

const PERSON = '\u{1F9D1}'
const ROBOT = '\u{1F916}'

const promptEditor = (page: Page): Locator => page.getByRole('region', {name: 'Prompt'}).getByRole('textbox')

const generatedEditor = (page: Page): Locator =>
  page.getByRole('region', {name: 'Generated source'}).getByRole('textbox')

const machineReply = (page: Page): Locator => page.getByRole('region', {name: 'Machine reply'}).getByRole('textbox')

const openGreetingExample = async (page: Page): Promise<void> => {
  await page.goto(`${E2E_ORIGIN}/docs`, {waitUntil: 'domcontentloaded', timeout: GOTO})
  await page.getByText(/The example above is live/i).scrollIntoViewIfNeeded()
  await expect(promptEditor(page)).toBeVisible({timeout: 30_000})
}

describe('/docs greeting example', () => {
  it('switches the generated tab and shows the selected file source', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1200}})
    await openGreetingExample(page)
    await page.getByRole('tab', {name: 'src/greeting.ts', exact: true}).click()
    await expect(generatedEditor(page)).toContainText('export function greet', {timeout: 15_000})
    await page.close()
  })

  it('moves tab selection with the arrow keys and swaps the editor content', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1200}})
    await openGreetingExample(page)
    const strip = page.getByRole('tablist', {name: 'Prompt and machine layer'})
    await strip.getByRole('tab', {name: `greeting.${PERSON}`, exact: true}).focus()
    await page.keyboard.press('ArrowRight')
    await expect(strip.getByRole('tab', {name: `greeting.${ROBOT}`, exact: true})).toHaveAttribute(
      'aria-selected',
      'true',
      {timeout: 10_000},
    )
    await expect(machineReply(page)).toContainText('kind', {timeout: 15_000})
    await page.close()
  })

  it('displays the person alias for the prompt and the robot alias for the machine reply', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1200}})
    await openGreetingExample(page)
    await expect(page.getByRole('tab', {name: `greeting.${PERSON}`, exact: true})).toBeVisible({timeout: 15_000})
    await expect(page.getByRole('tab', {name: `greeting.${ROBOT}`, exact: true})).toBeVisible({timeout: 15_000})
    await expect(page.getByRole('tab', {name: 'greeting.mapl', exact: true})).toHaveCount(0)
    await page.close()
  })

  it('activates the last generated tab and scrolls it fully into the strip', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1200}})
    await openGreetingExample(page)
    const lastTab = page.getByRole('tab', {name: 'vitest.config.ts', exact: true})
    await lastTab.click()
    await expect(lastTab).toBeInViewport({ratio: 0.99, timeout: 10_000})
    await page.close()
  })

  it('surfaces a frontmatter diagnostic in the status region when the prompt breaks', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1200}})
    await openGreetingExample(page)
    const editor = promptEditor(page)
    await editor.click()
    await page.keyboard.press(selectAll)
    await page.keyboard.insertText('no frontmatter here')
    await expect(editor).toContainText('no frontmatter here', {timeout: 10_000})
    const status = page.getByRole('region', {name: 'Interactive example'}).getByRole('status')
    await expect(status).toContainText('Line', {timeout: 10_000})
    await page.close()
  })

  it('opens the machine-layer reply tab and shows the mapl content', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1200}})
    await openGreetingExample(page)
    await page.getByRole('tab', {name: `greeting.${ROBOT}`, exact: true}).click()
    await expect(machineReply(page)).toContainText('kind', {timeout: 15_000})
    await page.close()
  })

  it('links a prompt sentence to its generated file when the attribution jump is clicked', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1200}})
    await openGreetingExample(page)
    await expect(generatedEditor(page)).toContainText('"name"', {timeout: 15_000})
    await promptEditor(page)
      .getByText(/Expose/)
      .first()
      .hover()
    await expect(page.getByRole('dialog', {name: 'Line trace'})).toBeVisible({timeout: 10_000})
    await page
      .getByRole('button', {name: /Go to src\/greeting\.ts/})
      .first()
      .click()
    await expect(generatedEditor(page)).toContainText('export function greet', {timeout: 15_000})
    await page.close()
  })

  it('keeps the interactive editor bounded within the viewport', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1200}})
    await openGreetingExample(page)
    const box = await promptEditor(page).boundingBox()
    expect(box).not.toBeNull()
    if (box) expect(box.height).toBeLessThanOrEqual(1200)
    await page.close()
  })
})

describe('/docs/writing-prompts prompt-only embed', () => {
  const openWritingPrompts = async (page: Page): Promise<Locator> => {
    await page.goto(`${E2E_ORIGIN}/docs/writing-prompts`, {waitUntil: 'domcontentloaded', timeout: GOTO})
    await page.getByText(/Every sentence here is a claim/).scrollIntoViewIfNeeded()
    const example = page.getByRole('region', {name: 'Interactive example'}).filter({hasText: 'Manage user sessions'})
    await expect(example.getByRole('textbox').first()).toBeVisible({timeout: 30_000})
    return example
  }

  it('renders a single full-width language region with no generated pane or resize handle', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1200}})
    const example = await openWritingPrompts(page)

    await expect(example.getByRole('region', {name: 'Prompt'})).toHaveCount(1, {timeout: 10_000})
    await expect(example.getByRole('region', {name: 'Generated source'})).toHaveCount(0)
    await expect(example.getByRole('separator', {name: 'Resize prompt and generated source'})).toHaveCount(0)
    await expect(example.getByRole('tablist')).toHaveCount(1)

    const promptBox = await example.getByRole('region', {name: 'Prompt'}).boundingBox()
    const exampleBox = await example.boundingBox()
    expect(promptBox).not.toBeNull()
    expect(exampleBox).not.toBeNull()
    expect(promptBox!.width).toBeGreaterThan(exampleBox!.width * 0.9)
    await page.close()
  })
})

describe('landing hero', () => {
  it('drags the divider and widens the prompt pane', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1000}})
    await page.goto(E2E_ORIGIN, {waitUntil: 'domcontentloaded', timeout: GOTO})

    await expect(page.getByRole('textbox').first()).toBeVisible({timeout: 30_000})
    const promptRegion = page.getByRole('region', {name: 'Prompt'})
    await expect(promptRegion).toHaveCount(1, {timeout: 20_000})
    const before = (await promptRegion.boundingBox())!.width

    const divider = page.getByRole('separator', {name: 'Resize prompt and generated source'})
    const box = (await divider.boundingBox())!
    const midX = box.x + box.width / 2
    const midY = box.y + box.height / 2
    await page.mouse.move(midX, midY)
    await page.mouse.down()
    await page.mouse.move(midX + 160, midY, {steps: 12})
    await page.mouse.up()

    await expect
      .poll(async () => (await promptRegion.boundingBox())?.width ?? 0, {timeout: 10_000})
      .toBeGreaterThan(before + 40)
    await page.close()
  })
})
