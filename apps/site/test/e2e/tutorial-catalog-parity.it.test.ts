import {readFileSync, readdirSync} from 'node:fs'
import {join, resolve} from 'node:path'
import {afterAll, beforeAll, describe, inject, it} from 'vitest'
import {expect} from 'playwright/test'
import {chromium, type Browser, type Locator, type Page} from 'playwright'
import {frontmatter} from 'fumadocs-core/content/md/frontmatter'

const E2E_ORIGIN = inject('e2eOrigin')
const contentDir = resolve(import.meta.dirname, '../../content/tutorial')

interface Lesson {
  id: string
  title: string
  fileNames: string[]
  checkLabels: string[]
  justifications: string[]
  completeOnVisit: boolean
}

const asRecord = (value: unknown): Record<string, unknown> =>
  value !== null && typeof value === 'object' ? (value as Record<string, unknown>) : {}

const lessonFromDir = (dir: string): Lesson => {
  const data = asRecord(frontmatter(readFileSync(join(contentDir, dir, 'lesson.mdx'), 'utf8')).data)
  const files = Array.isArray(data.files) ? (data.files as {name: string}[]) : []
  const checks = Array.isArray(data.checks) ? (data.checks as Record<string, unknown>[]) : []
  return {
    id: String(data.id),
    title: String(data.title),
    fileNames: files.map((file) => file.name),
    checkLabels: checks.map((check) => String(check.label)),
    justifications: checks
      .filter((check) => typeof check.justification === 'string')
      .map((check) => String(check.justification)),
    completeOnVisit: checks.length === 0,
  }
}

const lessonsById = new Map<string, Lesson>(
  readdirSync(contentDir, {withFileTypes: true})
    .filter((entry) => entry.isDirectory())
    .map((entry) => lessonFromDir(entry.name))
    .map((lesson) => [lesson.id, lesson]),
)

const registry = JSON.parse(readFileSync(join(contentDir, 'registry.json'), 'utf8')) as {bits: Record<string, number>}

const registryOrder = Object.entries(registry.bits)
  .toSorted((a, b) => a[1] - b[1])
  .map(([id]) => id)

const lessonById = (id: string): Lesson => {
  const lesson = lessonsById.get(id)
  if (!lesson) throw new Error(`registry.json lists lesson "${id}" but no content/tutorial/*/lesson.mdx declares it`)
  return lesson
}

const MOUNT = 15_000
const SETTLE = 8_000

let browser: Browser

beforeAll(async () => {
  browser = await chromium.launch()
})

afterAll(async () => {
  await browser?.close()
})

const rail = (page: Page): Locator => page.getByRole('navigation', {name: 'Lessons'})

const assertLessonRendered = async (page: Page, lesson: Lesson): Promise<void> => {
  await expect(page).toHaveURL((url) => url.pathname === `/tutorial/${lesson.id}`, {timeout: SETTLE})
  await expect(page.getByRole('heading', {name: lesson.title})).toBeVisible({timeout: MOUNT})

  for (const fileName of lesson.fileNames) {
    await expect(page.getByRole('tab', {name: fileName}).first()).toBeVisible({timeout: MOUNT})
  }

  if (lesson.completeOnVisit) {
    await expect(page.getByText('completes on its own')).toBeVisible({timeout: SETTLE})
  } else {
    for (const label of lesson.checkLabels) {
      await expect(page.getByRole('listitem').filter({hasText: label}).first()).toBeVisible({timeout: SETTLE})
    }
  }

  for (const justification of lesson.justifications) {
    await expect(page.getByText(justification)).toHaveCount(0)
  }
}

describe('a learner walking the lesson rail reaches every lesson through the real loader', () => {
  it('renders each lesson title, its starter files, and its objectives, with build-only justifications stripped', async () => {
    expect(registryOrder).toHaveLength(12)

    const firstId = registryOrder[0]
    if (firstId === undefined) throw new Error('registry.json declares no lessons')

    const page = await browser.newPage({viewport: {width: 1440, height: 900}})

    const first = lessonById(firstId)
    await page.goto(`${E2E_ORIGIN}/tutorial/${first.id}`, {waitUntil: 'domcontentloaded'})
    await assertLessonRendered(page, first)

    for (const id of registryOrder.slice(1)) {
      const lesson = lessonById(id)
      await rail(page).getByRole('link', {name: lesson.title, exact: true}).click()
      await assertLessonRendered(page, lesson)
    }

    await page.close()
  })
})
