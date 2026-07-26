import {afterAll, beforeAll, describe, inject, it} from 'vitest'
import {expect} from 'playwright/test'
import {chromium, type Browser, type Page} from 'playwright'

const E2E_ORIGIN = inject('e2eOrigin')

const fetchRaw = async (path: string): Promise<string> => {
  const response = await fetch(`${E2E_ORIGIN}${path}`, {headers: {accept: 'text/html'}})
  return response.text()
}

const withoutScripts = (html: string): string => html.replace(/<script\b[\s\S]*?<\/script>/gi, '')

let browser: Browser

beforeAll(async () => {
  browser = await chromium.launch()
})

afterAll(async () => {
  await browser?.close()
})

const staticDom = async (path: string): Promise<Page> => {
  const html = await fetchRaw(path)
  const page = await browser.newPage({viewport: {width: 1440, height: 900}})
  await page.setContent(withoutScripts(html), {waitUntil: 'domcontentloaded'})
  return page
}

describe('tutorial playground server-rendered static replica', () => {
  it('server-renders the lesson prompt into the playground region, not only into the hydration payload', async () => {
    const page = await staticDom('/tutorial/frontmatter')
    const region = page.getByRole('region', {name: 'Lesson example'})

    await expect(region).toContainText('greeting.napl')
    await expect(region).toContainText('module: greeting')
    await expect(region).toContainText('Expose a `greet` function')
    await page.close()
  })

  it('server-renders the Solve and Reset controls disabled before hydration', async () => {
    const page = await staticDom('/tutorial/frontmatter')

    await expect(page.getByRole('button', {name: 'Solve'})).toBeDisabled()
    await expect(page.getByRole('button', {name: 'Reset'})).toBeDisabled()
    await page.close()
  })

  it('drops the loading placeholder from the server response', async () => {
    const html = await fetchRaw('/tutorial/frontmatter')
    expect(html).not.toContain('Loading the editor')
  })

  it('shows the prompt at first paint and swaps in the live editor after hydration', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await page.goto(`${E2E_ORIGIN}/tutorial/frontmatter`, {waitUntil: 'domcontentloaded'})

    await expect(page.getByRole('tab', {name: /greeting\.napl/}).first()).toBeVisible({timeout: 15_000})
    await expect(page.getByText('module: greeting').first()).toBeVisible({timeout: 15_000})

    const editor = page.getByRole('textbox').first()
    await expect(editor).toBeVisible({timeout: 20_000})
    await expect(editor).toContainText('module: greeting', {timeout: 20_000})
    await page.close()
  })
})
