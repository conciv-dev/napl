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

const GOTO = 60_000
const MOUNT = 30_000

const QUERY_PAGE = `${E2E_ORIGIN}/docs/reference/query`
const REFERENCE_INDEX = `${E2E_ORIGIN}/docs/reference`

const THE_VERB_PARAGRAPH = /same expression language, same flags/
const THE_CANONICAL_DOCUMENT_PARAGRAPH = /never asks you to learn a second read command/

const QUERY_SOURCE_TITLE = /crates\/napl\/src\/query\.rs:\d+-\d+/
const NARROWER_THAN_THE_WHOLE_FILE = /crates\/napl\/src\/query\.rs:(?!1-)\d+-\d+/
const THE_WHOLE_FILE = /crates\/napl\/src\/query\.rs:1-\d+/

const DOCUMENT_SOURCE_TITLE = /crates\/napl\/src\/document\.rs:\d+-\d+/
const NARROWER_THAN_THE_WHOLE_DOCUMENT_FILE = /crates\/napl\/src\/document\.rs:(?!1-)\d+-\d+/
const THE_WHOLE_DOCUMENT_FILE = /crates\/napl\/src\/document\.rs:1-\d+/

const USAGE_PROXY_PAGE_PROSE = 'The first `napl agent` starts the capture sidecar'

const DESKTOP_SEARCH_TRIGGER = /^Search/

const openPage = async (path: string): Promise<Page> => {
  const page = await browser.newPage({viewport: {width: 1440, height: 1000}})
  await page.goto(path, {waitUntil: 'domcontentloaded', timeout: GOTO})
  return page
}

const ATTEMPT = 2_000

const article = (page: Page): Locator => page.getByRole('article')

const proseBlock = (page: Page, text: RegExp): Locator => article(page).getByRole('button', {name: text})

describe('reference pages the napl docs envelope generates', () => {
  it('renders a module page under the title and the section headings its prompt authored', async () => {
    const page = await openPage(QUERY_PAGE)

    await expect(page.getByRole('heading', {level: 1, name: 'Querying the store'})).toBeVisible({timeout: MOUNT})
    await expect(page.getByText('Read everything napl knows with one verb.')).toBeVisible({timeout: MOUNT})
    await expect(article(page).getByRole('heading', {level: 2, name: 'Docs as data'})).toBeVisible({timeout: MOUNT})

    await page.close()
  })

  it('lets a reader link straight to an authored section through its heading anchor', async () => {
    const page = await openPage(QUERY_PAGE)

    const anchor = article(page).getByRole('link', {name: 'Building agent context'})
    await expect(anchor).toBeVisible({timeout: MOUNT})
    await anchor.click()

    await expect(page).toHaveURL(/#building-agent-context$/, {timeout: MOUNT})
    await expect(article(page).getByRole('heading', {level: 2, name: 'Building agent context'})).toBeVisible({
      timeout: MOUNT,
    })

    await page.close()
  })

  it('opens a module page from the card the reference index shows for it', async () => {
    const page = await openPage(REFERENCE_INDEX)

    await expect(page.getByRole('heading', {level: 1, name: 'Reference'})).toBeVisible({timeout: MOUNT})
    const queryCard = article(page).getByRole('link', {name: /Querying the store/})
    await expect(queryCard).toBeVisible({timeout: MOUNT})
    await queryCard.click()

    await expect(page).toHaveURL(/\/docs\/reference\/query$/, {timeout: MOUNT})
    await expect(page.getByRole('heading', {level: 1, name: 'Querying the store'})).toBeVisible({timeout: MOUNT})

    await page.close()
  })
})

describe('the source behind a paragraph of reference prose', () => {
  it('answers a pointed-at paragraph with its narrowest source claim ahead of the whole file', async () => {
    const page = await openPage(QUERY_PAGE)
    const paragraph = proseBlock(page, THE_VERB_PARAGRAPH)
    const popup = page.getByRole('dialog', {name: 'Source'})

    await expect(async () => {
      await page.mouse.move(0, 0)
      await paragraph.hover()
      await expect(popup).toBeVisible({timeout: ATTEMPT})
    }).toPass({timeout: MOUNT})

    await expect(popup.getByText(QUERY_SOURCE_TITLE)).toHaveText([NARROWER_THAN_THE_WHOLE_FILE, THE_WHOLE_FILE], {
      timeout: MOUNT,
    })

    await page.close()
  })

  it('answers the same paragraph for a keyboard reader who focuses it and presses Enter', async () => {
    const page = await openPage(QUERY_PAGE)
    const paragraph = proseBlock(page, THE_VERB_PARAGRAPH)
    const popup = page.getByRole('dialog', {name: 'Source'})

    await expect(async () => {
      await paragraph.focus()
      await page.keyboard.press('Enter')
      await expect(popup).toBeVisible({timeout: ATTEMPT})
    }).toPass({timeout: MOUNT})

    await expect(popup.getByText(NARROWER_THAN_THE_WHOLE_FILE)).toBeVisible({timeout: MOUNT})

    await page.close()
  })

  it('sinks the whole-file claim below every narrower span for a paragraph with many of them', async () => {
    const page = await openPage(QUERY_PAGE)
    const paragraph = proseBlock(page, THE_CANONICAL_DOCUMENT_PARAGRAPH)
    const popup = page.getByRole('dialog', {name: 'Source'})

    await expect(async () => {
      await page.mouse.move(0, 0)
      await paragraph.hover()
      await expect(popup).toBeVisible({timeout: ATTEMPT})
    }).toPass({timeout: MOUNT})

    const claims = popup.getByText(DOCUMENT_SOURCE_TITLE)
    await expect(claims.first()).toHaveText(NARROWER_THAN_THE_WHOLE_DOCUMENT_FILE, {timeout: MOUNT})
    await expect(claims.last()).toHaveText(THE_WHOLE_DOCUMENT_FILE, {timeout: MOUNT})
    await expect(popup.getByText(THE_WHOLE_DOCUMENT_FILE)).toHaveCount(1, {timeout: MOUNT})

    await page.close()
  })

  it('offers each claimed span a link out to the same lines on GitHub', async () => {
    const page = await openPage(QUERY_PAGE)
    const paragraph = proseBlock(page, THE_CANONICAL_DOCUMENT_PARAGRAPH)
    const popup = page.getByRole('dialog', {name: 'Source'})

    await expect(async () => {
      await page.mouse.move(0, 0)
      await paragraph.hover()
      await expect(popup).toBeVisible({timeout: ATTEMPT})
    }).toPass({timeout: MOUNT})

    await expect(popup.getByRole('link', {name: 'Open crates/napl/src/document.rs on GitHub'}).first()).toBeVisible({
      timeout: MOUNT,
    })

    await page.close()
  })
})

describe('docs search over the generated reference', () => {
  it('finds the query reference from a phrase only its prose uses, and opens the page', async () => {
    const page = await openPage(`${E2E_ORIGIN}/docs`)
    const searchTrigger = page.getByRole('button', {name: DESKTOP_SEARCH_TRIGGER})
    const searchDialog = page.getByRole('dialog', {name: 'Search'})

    await expect(async () => {
      await searchTrigger.click()
      await expect(searchDialog).toBeVisible({timeout: ATTEMPT})
    }).toPass({timeout: MOUNT})

    await page.keyboard.type('napl q is jq over the store')

    const result = searchDialog.getByRole('button', {name: /Reference Querying the store/})
    await expect(result).toBeVisible({timeout: MOUNT})
    await result.click()

    await expect(page).toHaveURL(/\/docs\/reference\/query$/, {timeout: MOUNT})
    await expect(page.getByRole('heading', {level: 1, name: 'Querying the store'})).toBeVisible({timeout: MOUNT})

    await page.close()
  })

  it('reaches a second module page from a phrase only that page prose uses', async () => {
    const page = await openPage(`${E2E_ORIGIN}/docs`)
    const searchTrigger = page.getByRole('button', {name: DESKTOP_SEARCH_TRIGGER})
    const searchDialog = page.getByRole('dialog', {name: 'Search'})

    await expect(async () => {
      await searchTrigger.click()
      await expect(searchDialog).toBeVisible({timeout: ATTEMPT})
    }).toPass({timeout: MOUNT})

    await page.keyboard.type(USAGE_PROXY_PAGE_PROSE)

    const result = searchDialog.getByRole('button', {name: /Reference Usage capture for any AI agent/})
    await expect(result).toBeVisible({timeout: MOUNT})
    await result.click()

    await expect(page).toHaveURL(/\/docs\/reference\/usage_proxy$/, {timeout: MOUNT})
    await expect(page.getByRole('heading', {level: 1, name: 'Usage capture for any AI agent'})).toBeVisible({
      timeout: MOUNT,
    })
    await expect(
      page.getByRole('article').getByRole('heading', {level: 2, name: 'One sidecar per workspace'}),
    ).toBeVisible({timeout: MOUNT})

    await page.close()
  })
})
