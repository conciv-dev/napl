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

const MOUNT = 30_000

const region = (page: Page): Locator => page.getByRole('region', {name: 'Interactive example'})
const scrubber = (page: Page): Locator => region(page).getByRole('slider', {name: 'Replay position'})
const positionCounter = (page: Page, text: string): Locator => region(page).getByText(text)

const openHero = async (page: Page): Promise<Locator> => {
  await page.goto(E2E_ORIGIN, {waitUntil: 'domcontentloaded'})
  await expect(page.getByRole('textbox').first()).toBeVisible({timeout: MOUNT})
  const generate = page.getByRole('button', {name: 'Generate'})
  await expect(generate).toBeEnabled({timeout: MOUNT})
  await expect(scrubber(page)).toBeVisible({timeout: MOUNT})
  return generate
}

describe('landing hero replay controls', () => {
  it('scrubs the replay position slider to the end of the recorded generation', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1000}})
    await openHero(page)

    const scrub = scrubber(page)
    await expect(scrub).toHaveValue('0')
    await expect(positionCounter(page, '0/4')).toBeVisible()

    await scrub.focus()
    await page.keyboard.press('End')

    await expect(scrub).toHaveValue('4')
    await expect(positionCounter(page, '4/4')).toBeVisible()
    await page.close()
  })

  it('steps the replay position forward one recorded event with the arrow keys', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1000}})
    await openHero(page)

    const scrub = scrubber(page)
    await expect(scrub).toHaveValue('0')

    await scrub.focus()
    await page.keyboard.press('ArrowRight')

    await expect(scrub).toHaveValue('1')
    await expect(positionCounter(page, '1/4')).toBeVisible()
    await page.close()
  })

  it('plays the recorded generation forward when Generate is pressed', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 1000}})
    const generate = await openHero(page)

    const scrub = scrubber(page)
    await expect(scrub).toHaveValue('0')

    await generate.click()

    await expect(scrub).not.toHaveValue('0')
    await page.close()
  })
})
