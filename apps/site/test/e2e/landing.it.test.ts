import {afterAll, beforeAll, describe, expect, inject, it} from 'vitest'
import {chromium, type Browser, type Locator} from 'playwright'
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
    await editor.waitFor({state: 'visible', timeout: 30_000})

    const generate = page.getByRole('button', {name: 'Generate'})
    await expect.poll(() => generate.count(), {timeout: 30_000}).toBe(1)
    await expect.poll(() => generate.isEnabled(), {timeout: 15_000}).toBe(true)
    await generate.click()

    await page.getByRole('link', {name: /Read the docs/i}).waitFor({state: 'visible', timeout: 10_000})
    await page.close()
  })

  it('moves tab selection with the scroll settled immediately under reduced motion', async () => {
    const context = await browser.newContext({
      viewport: {width: 1440, height: 1000},
      reducedMotion: 'reduce',
    })
    const page = await context.newPage()
    await page.goto(E2E_ORIGIN, {waitUntil: 'domcontentloaded'})
    await page.getByRole('textbox').first().waitFor({state: 'visible', timeout: 30_000})

    const strip = page.getByRole('tablist', {name: 'Generated code'})
    await strip.waitFor({state: 'visible', timeout: 20_000})
    const lastTab = strip.getByRole('tab').last()
    await lastTab.click()

    await expect.poll(() => lastTab.getAttribute('aria-selected'), {timeout: 10_000}).toBe('true')

    const settledInStrip = async (tab: Locator): Promise<boolean> => {
      const tabBox = await tab.boundingBox()
      const stripBox = await strip.boundingBox()
      if (!tabBox || !stripBox) return false
      return tabBox.x >= stripBox.x - 1 && tabBox.x + tabBox.width <= stripBox.x + stripBox.width + 1
    }

    await expect.poll(() => settledInStrip(lastTab), {timeout: 10_000}).toBe(true)
    const first = await settledInStrip(lastTab)
    const second = await settledInStrip(lastTab)
    expect(first).toBe(true)
    expect(second).toBe(true)
    await context.close()
  })
})
