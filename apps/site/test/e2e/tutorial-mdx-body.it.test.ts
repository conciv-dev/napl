import {afterAll, beforeAll, describe, inject, it} from 'vitest'
import {expect} from 'playwright/test'
import {chromium, type Browser} from 'playwright'

const E2E_ORIGIN = inject('e2eOrigin')

const MOUNT = 15_000
const SETTLE = 8_000

let browser: Browser

beforeAll(async () => {
  browser = await chromium.launch()
})

afterAll(async () => {
  await browser?.close()
})

describe('tutorial lesson body renders the MDX registry', () => {
  it('renders a registry code block from lesson prose, with an accessible copy control', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await page.goto(`${E2E_ORIGIN}/tutorial/frontmatter`, {waitUntil: 'domcontentloaded'})
    await page.getByRole('heading', {name: 'Make it parse'}).waitFor({state: 'visible', timeout: MOUNT})

    const body = page.getByRole('article')
    const copyControl = body.getByRole('button', {name: 'Copy Text'})
    await copyControl.first().waitFor({state: 'visible', timeout: SETTLE})
    expect(await copyControl.count()).toBeGreaterThan(0)

    await page.close()
  })
})
