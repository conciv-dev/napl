import {afterAll, beforeAll, describe, inject, it} from 'vitest'
import {expect} from 'playwright/test'
import {chromium, type Browser} from 'playwright'
import {cookieHeader, fetchHtml, isDark, PRE_PAINT_MARKER} from './theme-support'

const E2E_ORIGIN = inject('e2eOrigin')

let browser: Browser

beforeAll(async () => {
  browser = await chromium.launch()
})

afterAll(async () => {
  await browser?.close()
})

describe('explicit theme is served from ssr without the pre-paint resolver', () => {
  it('renders the chosen theme class server-side and drops the resolver script after choosing light then dark', async () => {
    const context = await browser.newContext({colorScheme: 'light'})
    const page = await context.newPage()
    await page.goto(E2E_ORIGIN, {waitUntil: 'domcontentloaded'})

    const toggle = page.getByRole('button', {name: 'Toggle theme'})
    await expect(toggle).toBeVisible({timeout: 30_000})

    await toggle.click()
    expect(await isDark(page)).toBe(true)
    await toggle.click()
    expect(await isDark(page)).toBe(false)
    await toggle.click()
    expect(await isDark(page)).toBe(true)

    await expect
      .poll(
        async () => {
          const {html} = await fetchHtml(E2E_ORIGIN, '/', cookieHeader(await context.cookies()))
          return /<html[^>]*\bclass="[^"]*\bdark\b/.test(html)
        },
        {timeout: 15_000},
      )
      .toBe(true)

    const cookie = cookieHeader(await context.cookies())
    const {status, html} = await fetchHtml(E2E_ORIGIN, '/', cookie)
    expect(status).toBe(200)
    expect(html).toMatch(/<html[^>]*\bclass="[^"]*\bdark\b/)
    expect(html).not.toContain(PRE_PAINT_MARKER)

    await page.reload({waitUntil: 'domcontentloaded'})
    expect(await isDark(page)).toBe(true)

    await context.close()
  })
})
