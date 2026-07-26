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

const landmarks: ReadonlyArray<{path: string; label: string; landmark: (page: Page) => Locator}> = [
  {path: '/', label: 'landing hero', landmark: (page) => page.getByRole('textbox').first()},
  {path: '/docs', label: 'docs page heading', landmark: (page) => page.getByRole('heading').first()},
  {path: '/tutorial', label: 'tutorial lesson heading', landmark: (page) => page.getByRole('heading').first()},
  {
    path: '/source',
    label: 'source page heading',
    landmark: (page) => page.getByRole('heading', {name: /napl toolchain source/i}),
  },
]

describe('root loader renders every top-level route', () => {
  for (const {path, label, landmark} of landmarks) {
    it(`renders ${path} with a visible ${label} and no page error`, async () => {
      const page = await browser.newPage({viewport: {width: 1440, height: 1000}})
      const errors: Error[] = []
      page.on('pageerror', (error) => errors.push(error))

      const response = await page.goto(`${E2E_ORIGIN}${path}`, {waitUntil: 'domcontentloaded', timeout: 60_000})
      expect(response?.status()).toBeLessThan(400)

      await landmark(page).waitFor({state: 'visible', timeout: 30_000})
      expect(errors).toEqual([])

      await page.close()
    })
  }
})
