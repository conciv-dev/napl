import {afterAll, beforeAll, describe, inject, it} from 'vitest'
import {expect} from 'playwright/test'
import {chromium, type Browser} from 'playwright'
const E2E_ORIGIN = inject('e2eOrigin')

let browser: Browser

beforeAll(async () => {
  browser = await chromium.launch()
})

afterAll(async () => {
  await browser?.close()
})

describe('landing hero', () => {
  it('mounts the interactive hero playground and keeps the page clickable', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1000}})
    await page.goto(E2E_ORIGIN, {waitUntil: 'domcontentloaded'})

    const editor = page.getByRole('textbox').first()
    await expect(editor).toBeVisible({timeout: 30_000})

    const generate = page.getByRole('button', {name: 'Generate'})
    await expect(generate).toHaveCount(1, {timeout: 30_000})
    await expect(generate).toBeEnabled({timeout: 15_000})
    await generate.click()

    await expect(page.getByRole('link', {name: /Read the docs/i})).toBeVisible({timeout: 10_000})
    await page.close()
  })

  it('settles the selected generated tab fully into the strip immediately under reduced motion', async () => {
    const context = await browser.newContext({
      viewport: {width: 1440, height: 1000},
      reducedMotion: 'reduce',
    })
    const page = await context.newPage()
    await page.goto(E2E_ORIGIN, {waitUntil: 'domcontentloaded'})
    await expect(page.getByRole('textbox').first()).toBeVisible({timeout: 30_000})

    const strip = page.getByRole('tablist', {name: 'Generated code'})
    await expect(strip).toBeVisible({timeout: 20_000})
    const lastTab = strip.getByRole('tab').last()
    await lastTab.click()

    await expect(lastTab).toHaveAttribute('aria-selected', 'true', {timeout: 10_000})

    await expect(lastTab).toBeInViewport({ratio: 0.99, timeout: 10_000})
    await context.close()
  })
})
