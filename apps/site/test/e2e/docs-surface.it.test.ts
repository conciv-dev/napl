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

const coloredTokenCount = (region: Locator): Promise<number> =>
  region.evaluate(
    (root) =>
      Array.from(root.querySelectorAll('span')).filter((span) => {
        const color = getComputedStyle(span).color
        return color !== '' && color !== 'rgb(0, 0, 0)'
      }).length,
  )

const promptEditor = (page: Page): Locator => page.getByRole('region', {name: 'Prompt'}).getByRole('textbox')

describe('docs static rendering', () => {
  it('highlights fenced code blocks in the docs', async () => {
    const page = await browser.newPage()
    await page.goto(`${E2E_ORIGIN}/docs/file-formats`, {waitUntil: 'domcontentloaded', timeout: GOTO})
    await expect(page.getByRole('heading').first()).toBeVisible({timeout: 20_000})
    const docsArticle = page.getByRole('article')
    await expect(docsArticle).toBeVisible({timeout: 20_000})
    await expect
      .poll(
        () =>
          docsArticle.evaluate(
            (root) =>
              Array.from(root.querySelectorAll('pre span')).filter((span) => {
                const color = getComputedStyle(span).color
                return color !== '' && color !== 'rgb(0, 0, 0)'
              }).length,
          ),
        {timeout: 20_000},
      )
      .toBeGreaterThan(0)
    await page.close()
  })

  it('serves llms-full.txt', async () => {
    const response = await fetch(`${E2E_ORIGIN}/llms-full.txt`)
    expect(response.status).toBe(200)
    const body = await response.text()
    expect(body.length).toBeGreaterThan(100)
  })
})

describe('docs interactive examples', () => {
  it('hydrates a docs NaplExample into a live editor with an attribution tooltip', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1400}})
    await page.goto(`${E2E_ORIGIN}/docs`, {waitUntil: 'domcontentloaded', timeout: GOTO})

    const editor = promptEditor(page)
    await editor.scrollIntoViewIfNeeded()
    await expect(editor).toBeVisible({timeout: 30_000})

    await editor
      .getByText(/Expose/)
      .first()
      .hover()
    await expect(page.getByRole('dialog', {name: 'Line trace'})).toBeVisible({timeout: 10_000})
    await expect(page.getByRole('button', {name: /Go to/}).first()).toBeVisible({timeout: 10_000})
    await page.close()
  })

  it('keeps a docs NaplExample editor bounded within the viewport', async () => {
    const height = 720
    const page = await browser.newPage({viewport: {width: 1280, height}})
    await page.goto(`${E2E_ORIGIN}/docs`, {waitUntil: 'domcontentloaded', timeout: GOTO})

    const editor = promptEditor(page)
    await editor.scrollIntoViewIfNeeded()
    await expect(editor).toBeVisible({timeout: 30_000})
    await expect.poll(() => coloredTokenCount(editor), {timeout: 15_000}).toBeGreaterThan(0)

    const box = await editor.boundingBox()
    expect(box).not.toBeNull()
    if (box) expect(box.height).toBeLessThanOrEqual(height)
    await page.close()
  })
})
