import {afterAll, beforeAll, describe, expect, it} from 'vitest'
import {chromium, type Browser} from 'playwright'
import {E2E_ORIGIN} from './global-setup'

let browser: Browser

beforeAll(async () => {
  browser = await chromium.launch()
})

afterAll(async () => {
  await browser?.close()
})

const normalize = (text: string): string => text.replace(/​/g, '').replace(/\s+/g, ' ').trim()

describe('landing hero hydration', () => {
  it('swaps the SSR fallback for the live playground with zero layout shift and identical text', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await page.route('**/napl-playground-impl*', async (route) => {
      await new Promise((resolve) => setTimeout(resolve, 2000))
      await route.continue()
    })
    await page.goto(E2E_ORIGIN, {waitUntil: 'domcontentloaded'})

    const mount = page.locator('[data-playground-mount="greeting"]')
    await mount.waitFor({state: 'visible', timeout: 15_000})

    await page.waitForSelector('[data-hero-fallback="greeting"]', {timeout: 5_000})
    const fallbackBox = await mount.boundingBox()
    const fallbackText = normalize(
      await page.locator('[data-hero-fallback="greeting"] [data-pane="language"] .napl-static-content').innerText(),
    )

    await page.waitForSelector('[data-playground-root="greeting"]', {timeout: 20_000})
    await page.waitForFunction(() => !document.querySelector('[data-hero-fallback="greeting"]'), undefined, {
      timeout: 20_000,
    })
    const clientBox = await mount.boundingBox()
    const clientText = normalize(
      await page.locator('[data-playground-root="greeting"] [data-pane="language"] .cm-content').innerText(),
    )

    expect(fallbackBox).not.toBeNull()
    expect(clientBox).not.toBeNull()
    if (!fallbackBox || !clientBox) throw new Error('missing bounding boxes')

    expect(Math.round(clientBox.height)).toBe(Math.round(fallbackBox.height))
    expect(Math.round(clientBox.width)).toBe(Math.round(fallbackBox.width))
    expect(clientText).toBe(fallbackText)
    expect(clientText).toContain('module: greeting')

    await page.close()
  })
})
