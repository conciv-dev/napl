import {afterAll, beforeAll, describe, inject, it} from 'vitest'
import {expect} from 'playwright/test'
import {chromium, type Browser} from 'playwright'
import {applicationStorageKeys, cookieHeader, fetchHtml, isDark, readDocumentCookie, readStorage} from './theme-support'

const E2E_ORIGIN = inject('e2eOrigin')

let browser: Browser

beforeAll(async () => {
  browser = await chromium.launch()
})

afterAll(async () => {
  await browser?.close()
})

describe('theme persists through the http-only napl-prefs cookie', () => {
  it('survives a reload and never exposes theme data to document.cookie or web storage', async () => {
    const context = await browser.newContext({colorScheme: 'light'})
    const page = await context.newPage()
    await page.goto(E2E_ORIGIN, {waitUntil: 'domcontentloaded'})

    const toggle = page.getByRole('button', {name: 'Toggle theme'})
    await expect(toggle).toBeVisible({timeout: 30_000})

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

    await page.reload({waitUntil: 'domcontentloaded'})
    expect(await isDark(page)).toBe(true)

    const prefsCookie = (await context.cookies()).find((cookie) => cookie.name === 'napl-prefs')
    expect(prefsCookie).toBeDefined()
    expect(prefsCookie?.httpOnly).toBe(true)

    const documentCookie = await readDocumentCookie(page)
    expect(documentCookie).not.toContain('napl-prefs')
    expect(documentCookie).not.toContain('theme')
    expect(documentCookie).not.toMatch(/\b(dark|light|system)\b/)

    const storage = await readStorage(page)
    expect(applicationStorageKeys(storage)).toEqual([])

    await context.close()
  })
})
