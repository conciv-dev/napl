import {platform, tmpdir} from 'node:os'
import {join} from 'node:path'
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

const MOUNT = 15_000
const SETTLE = 8_000
const TICK = 5_000

const selectAll = platform() === 'darwin' ? 'Meta+a' : 'Control+a'

const editorOf = (page: Page): Locator => page.getByRole('textbox').first()

const openLesson = async (page: Page, lessonId: string, title: string): Promise<void> => {
  await page.goto(`${E2E_ORIGIN}/tutorial/${lessonId}`, {waitUntil: 'domcontentloaded'})
  await page.getByRole('heading', {name: title}).waitFor({state: 'visible', timeout: MOUNT})
  await editorOf(page).waitFor({state: 'visible', timeout: MOUNT})
}

const setPrompt = async (page: Page, content: string): Promise<void> => {
  const editor = editorOf(page)
  await editor.click()
  await page.keyboard.press(selectAll)
  await page.keyboard.insertText(content)
}

const railTick = (page: Page, title: string): Locator => page.getByRole('link', {name: `${title} completed`})

const completeBanner = (page: Page): Locator => page.getByText('Lesson complete')

describe('tutorial phase 1', () => {
  it('completes lesson 2 by editing the prompt to fix the frontmatter', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openLesson(page, 'frontmatter', 'Make it parse')
    await page
      .getByText('Fix the frontmatter so the prompt parses cleanly.')
      .waitFor({state: 'visible', timeout: SETTLE})
    expect(await completeBanner(page).count()).toBe(0)

    await setPrompt(page, '---\nmodule: greeting\ntargets: [typescript]\n---\n# Greeting\n')
    await completeBanner(page).waitFor({state: 'visible', timeout: SETTLE})
    await railTick(page, 'Make it parse').waitFor({state: 'visible', timeout: TICK})
    await page.close()
  })

  it('keeps completion after Reset restores the starting files', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openLesson(page, 'frontmatter', 'Make it parse')
    await setPrompt(page, '---\nmodule: greeting\ntargets: [typescript]\n---\n# Greeting\n')
    await completeBanner(page).waitFor({state: 'visible', timeout: SETTLE})

    await page.getByRole('button', {name: 'Reset'}).click()
    await expect(completeBanner(page)).toHaveCount(0, {timeout: SETTLE})
    await railTick(page, 'Make it parse').waitFor({state: 'visible', timeout: TICK})
    await page.close()
  })

  it('persists progress across a reload', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openLesson(page, 'frontmatter', 'Make it parse')
    await setPrompt(page, '---\nmodule: greeting\ntargets: [typescript]\n---\n# Greeting\n')
    await completeBanner(page).waitFor({state: 'visible', timeout: SETTLE})

    await page.reload({waitUntil: 'domcontentloaded'})
    await railTick(page, 'Make it parse').waitFor({state: 'visible', timeout: MOUNT})
    await page.close()
  })

  it('does not complete lesson 3 on the starter, then completes when the module is named', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openLesson(page, 'name-your-module', 'Name your module')
    await page.getByText('module is set').waitFor({state: 'visible', timeout: SETTLE})
    expect(await completeBanner(page).count()).toBe(0)

    await setPrompt(
      page,
      '---\nmodule: clock\ntargets: [typescript]\ntests:\n  - name: formats midnight\n    given: { hour: 0, minute: 0 }\n    expect: { text: "00:00" }\n---\n# Clock\n',
    )
    await completeBanner(page).waitFor({state: 'visible', timeout: SETTLE})
    await page.close()
  })

  it('does not complete lesson 4 on the placeholder body, then completes when the spec sentence is written', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openLesson(page, 'the-body-is-the-spec', 'The body is the spec')
    await page
      .getByRole('listitem')
      .filter({hasText: 'Body states the greeting form'})
      .waitFor({state: 'visible', timeout: SETTLE})
    expect(await completeBanner(page).count()).toBe(0)

    await setPrompt(
      page,
      '---\nmodule: greeting\ntargets: [typescript]\ntests:\n  - name: greets by name\n    given: { name: World }\n    expect: { message: "Hello, World!" }\n---\n# Greeting\n\nExpose a greet function that returns Hello, <name>! for a person.\n',
    )
    await completeBanner(page).waitFor({state: 'visible', timeout: SETTLE})
    await page.close()
  })

  it('completes lesson 4 via Solve and stays complete after a reload with no edit', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openLesson(page, 'the-body-is-the-spec', 'The body is the spec')
    await page.getByRole('button', {name: 'Solve'}).click()
    await completeBanner(page).waitFor({state: 'visible', timeout: SETTLE})

    await expect(editorOf(page)).toBeInViewport({ratio: 0.99, timeout: SETTLE})

    await page.reload({waitUntil: 'domcontentloaded'})
    await railTick(page, 'The body is the spec').waitFor({state: 'visible', timeout: MOUNT})
    await completeBanner(page).waitFor({state: 'visible', timeout: SETTLE})
    await page.close()
  })

  it('sends a returning learner from /tutorial to their first incomplete lesson', async () => {
    const page = await browser.newPage({viewport: {width: 1440, height: 900}})
    await openLesson(page, 'what-is-a-prompt', 'What is a prompt?')
    await completeBanner(page).waitFor({state: 'visible', timeout: SETTLE})

    await expect(page).toHaveURL(/[?&]p=/, {timeout: SETTLE})
    const progressParam = new URL(page.url()).searchParams.get('p') ?? ''

    await page.goto(`${E2E_ORIGIN}/tutorial?p=${encodeURIComponent(progressParam)}`, {
      waitUntil: 'domcontentloaded',
    })
    await page.waitForURL((url) => url.pathname === '/tutorial/frontmatter', {timeout: SETTLE})
    await page.getByRole('heading', {name: 'Make it parse'}).waitFor({state: 'visible', timeout: MOUNT})
    await page.close()
  })

  it('returns a 404 for an unknown lesson id', async () => {
    const page = await browser.newPage({viewport: {width: 1280, height: 720}})
    const response = await page.goto(`${E2E_ORIGIN}/tutorial/does-not-exist`, {waitUntil: 'domcontentloaded'})
    expect(response?.status()).toBe(404)
    await page.getByText('Page Not Found').waitFor({state: 'visible', timeout: TICK})
    await page.close()
  })

  it('navigates lessons through the mobile sheet below the rail breakpoint', async () => {
    const page = await browser.newPage({viewport: {width: 390, height: 844}})
    await openLesson(page, 'frontmatter', 'Make it parse')
    expect(await page.getByRole('navigation', {name: 'Lessons'}).count()).toBe(0)

    await page.getByRole('button', {name: /Lessons/}).click()
    const sheet = page.getByRole('dialog')
    await sheet.waitFor({state: 'visible', timeout: TICK})
    await sheet.getByRole('link', {name: 'Name your module'}).click()

    await page.waitForURL(`${E2E_ORIGIN}/tutorial/name-your-module`, {timeout: SETTLE})
    await page.getByRole('heading', {name: 'Name your module'}).waitFor({state: 'visible', timeout: MOUNT})
    await page.close()
  })

  it('renders every lesson width and theme without horizontal overflow', async () => {
    for (const {width, height} of [
      {width: 1440, height: 900},
      {width: 1280, height: 720},
    ]) {
      for (const theme of ['light', 'dark'] as const) {
        const page = await browser.newPage({viewport: {width, height}, colorScheme: theme})
        await openLesson(page, 'the-body-is-the-spec', 'The body is the spec')
        const isDark = await page.evaluate(() => document.documentElement.classList.contains('dark'))
        expect(isDark).toBe(theme === 'dark')
        const overflow = await page.evaluate(() => {
          const el = document.scrollingElement ?? document.documentElement
          return el.scrollWidth - el.clientWidth
        })
        expect(overflow).toBeLessThanOrEqual(2)
        await page.screenshot({path: join(tmpdir(), `tutorial-${width}x${height}-${theme}.png`)})
        await page.close()
      }
    }
  })
})
