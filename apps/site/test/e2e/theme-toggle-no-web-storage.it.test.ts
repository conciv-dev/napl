import {afterAll, beforeAll, describe, inject, it} from 'vitest'
import {expect} from 'playwright/test'
import {chromium, type Browser} from 'playwright'
import {readStorage} from './theme-support'

const E2E_ORIGIN = inject('e2eOrigin')

let browser: Browser

beforeAll(async () => {
  browser = await chromium.launch()
})

afterAll(async () => {
  await browser?.close()
})

describe('theme toggle keeps web storage empty and routes prefs to the cookie', () => {
  it('writes nothing to localStorage or sessionStorage when toggled in both directions', async () => {
    const context = await browser.newContext({viewport: {width: 1440, height: 1000}})
    const page = await context.newPage()
    await page.goto(E2E_ORIGIN, {waitUntil: 'domcontentloaded'})

    const toggle = page.getByRole('button', {name: 'Toggle theme'})
    await toggle.waitFor({state: 'visible', timeout: 30_000})

    await toggle.click()
    await expect
      .poll(async () => (await context.cookies()).some((cookie) => cookie.name === 'napl-prefs'), {timeout: 15_000})
      .toBe(true)

    await toggle.click()
    await expect.poll(() => context.cookies().then((all) => all.length), {timeout: 15_000}).toBeGreaterThan(0)

    const storage = await readStorage(page)
    expect(storage.local.keys).toEqual([])
    expect(storage.local.length).toBe(0)
    expect(storage.session.keys).toEqual([])
    expect(storage.session.length).toBe(0)

    await context.close()
  })
})
