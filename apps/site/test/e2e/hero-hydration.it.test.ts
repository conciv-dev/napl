import {afterAll, beforeAll, describe, expect, inject, it} from 'vitest'
import {chromium, type Browser} from 'playwright'
const E2E_ORIGIN = inject('e2eOrigin')

let browser: Browser

beforeAll(async () => {
  browser = await chromium.launch()
})

afterAll(async () => {
  await browser?.close()
})

describe('landing hero hydration', () => {
  it('swaps the SSR fallback for the live editor with the same text and no layout shift', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await page.route('**/napl-playground-impl*', async (route) => {
      await new Promise((resolve) => setTimeout(resolve, 2000))
      await route.continue()
    })
    await page.goto(E2E_ORIGIN, {waitUntil: 'domcontentloaded'})

    const region = page.getByRole('region', {name: 'Interactive example'})
    await region.waitFor({state: 'visible', timeout: 15_000})
    await page.getByText('module: greeting').first().waitFor({state: 'visible', timeout: 15_000})
    const fallbackBox = await region.boundingBox()
    expect(fallbackBox).not.toBeNull()

    const editor = page.getByRole('textbox').first()
    await editor.waitFor({state: 'visible', timeout: 20_000})
    await expect.poll(() => editor.textContent(), {timeout: 20_000}).toContain('module: greeting')
    await expect.poll(() => region.count(), {timeout: 20_000}).toBe(1)

    const liveBox = await region.boundingBox()
    expect(liveBox).not.toBeNull()
    expect(Math.abs(liveBox!.width - fallbackBox!.width)).toBeLessThanOrEqual(2)
    expect(Math.abs(liveBox!.height - fallbackBox!.height)).toBeLessThanOrEqual(2)
    await page.close()
  })
})
