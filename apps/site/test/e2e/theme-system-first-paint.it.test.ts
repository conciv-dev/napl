import {afterAll, beforeAll, describe, inject, it} from 'vitest'
import {expect} from 'playwright/test'
import {chromium, type Browser} from 'playwright'
import {fetchHtml, isDark, PRE_PAINT_MARKER} from './theme-support'

const E2E_ORIGIN = inject('e2eOrigin')

let browser: Browser

beforeAll(async () => {
  browser = await chromium.launch()
})

afterAll(async () => {
  await browser?.close()
})

describe('system preference resolves on first paint without a flash', () => {
  it('embeds the pre-paint resolver in the server response for the default system preference', async () => {
    const {status, html} = await fetchHtml(E2E_ORIGIN, '/')
    expect(status).toBe(200)
    expect(html).toContain(PRE_PAINT_MARKER)
  })

  it('applies the dark class on a cold load under emulated prefers-color-scheme dark', async () => {
    const context = await browser.newContext({colorScheme: 'dark'})
    const page = await context.newPage()
    await page.goto(E2E_ORIGIN, {waitUntil: 'domcontentloaded'})
    await page.getByRole('button', {name: 'Toggle theme'}).waitFor({state: 'visible', timeout: 30_000})
    expect(await isDark(page)).toBe(true)
    await context.close()
  })

  it('leaves the dark class off on a cold load under emulated prefers-color-scheme light', async () => {
    const context = await browser.newContext({colorScheme: 'light'})
    const page = await context.newPage()
    await page.goto(E2E_ORIGIN, {waitUntil: 'domcontentloaded'})
    await page.getByRole('button', {name: 'Toggle theme'}).waitFor({state: 'visible', timeout: 30_000})
    expect(await isDark(page)).toBe(false)
    await context.close()
  })
})
