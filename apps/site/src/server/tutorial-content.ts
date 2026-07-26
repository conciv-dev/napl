import type {ReplayFixture} from '@napl-lang/editor'
import {tutorialSource} from '@/lib/tutorial-source'
import {promptFileName, type TutorialLessonData, type TutorialLessonFile} from '@/lib/tutorial'
import {
  replayFixtureSchema,
  tutorialFixturePayloadSchema,
  tutorialRouteMetadataSchema,
  type TutorialRouteMetadata,
} from '@/lib/tutorial-schema'
import type {TutorialStaticData} from '@/components/tutorial/tutorial-playground-static'
import registryJson from '../../content/tutorial/registry.json'

const rawFiles = import.meta.glob('../../content/tutorial/*/files/*', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>

const rawSolutions = import.meta.glob('../../content/tutorial/*/solution/*', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>

const rawReplay = import.meta.glob('../../content/tutorial/*/replay/*.json', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>

export interface TutorialLessonMeta {
  id: string
  dir: string
  slug: string[]
  part: number
  partTitle: string
  order: number
  title: string
  objective: string
  engine: 'none' | 'replay' | 'live'
  checkCount: number
  completeOnVisit: boolean
}

export interface TutorialPart {
  part: number
  title: string
  lessonIds: string[]
}

export interface TutorialIndex {
  lessons: TutorialLessonMeta[]
  parts: TutorialPart[]
  firstLessonId: string
}

export interface LessonBundle {
  metadata: TutorialRouteMetadata
  path: string
  staticData: TutorialStaticData
  lessonData: TutorialLessonData
}

type TutorialPage = ReturnType<typeof tutorialSource.getPages>[number]

const registryBits = (registryJson as {bits: Record<string, number>}).bits

const dirOfKey = (key: string): string => {
  const match = /content\/tutorial\/([^/]+)\//.exec(key)
  if (!match || match[1] === undefined) throw new Error(`tutorial content: cannot read lesson directory from "${key}"`)
  return match[1]
}

const displayNameOfKey = (key: string): string => {
  const base = key.slice(key.lastIndexOf('/') + 1)
  const stripped = base.slice(0, -4)
  return base.endsWith('.txt') && stripped.endsWith('.napl') ? stripped : base
}

const groupByDir = (raw: Record<string, string>): Map<string, Map<string, string>> => {
  const byDir = new Map<string, Map<string, string>>()
  for (const [key, content] of Object.entries(raw)) {
    const dir = dirOfKey(key)
    const display = displayNameOfKey(key)
    let files = byDir.get(dir)
    if (!files) {
      files = new Map<string, string>()
      byDir.set(dir, files)
    }
    if (files.has(display)) {
      throw new Error(`tutorial content: two files in ${dir} map to the display name "${display}"`)
    }
    files.set(display, content)
  }
  return byDir
}

const filesByDir = groupByDir(rawFiles)
const solutionsByDir = groupByDir(rawSolutions)

const dirOf = (page: TutorialPage): string => page.slugs[0] ?? ''

const metaOf = (page: TutorialPage): TutorialLessonMeta => {
  const data = page.data
  return {
    id: data.id,
    dir: dirOf(page),
    slug: [...page.slugs],
    part: data.part,
    partTitle: data.partTitle,
    order: data.order,
    title: data.title,
    objective: data.objective,
    engine: data.engine,
    checkCount: data.checks.length,
    completeOnVisit: data.checks.length === 0,
  }
}

const assertRegistryPagesConsistent = (pages: TutorialPage[]): void => {
  const registryIds = Object.keys(registryBits)
  const pageCountById = new Map<string, number>()
  for (const page of pages) pageCountById.set(page.data.id, (pageCountById.get(page.data.id) ?? 0) + 1)

  const duplicatePageIds = [...pageCountById.entries()].filter(([, count]) => count > 1).map(([id]) => id)
  if (duplicatePageIds.length > 0) {
    throw new Error(`tutorial registry: lesson page ids appear more than once: ${duplicatePageIds.join(', ')}`)
  }

  const pagesMissingFromRegistry = [...pageCountById.keys()].filter((id) => !Object.hasOwn(registryBits, id))
  if (pagesMissingFromRegistry.length > 0) {
    throw new Error(`tutorial registry: lesson pages absent from registry.json: ${pagesMissingFromRegistry.join(', ')}`)
  }

  const registryIdsWithoutPage = registryIds.filter((id) => !pageCountById.has(id))
  if (registryIdsWithoutPage.length > 0) {
    throw new Error(`tutorial registry: registry.json ids without a lesson page: ${registryIdsWithoutPage.join(', ')}`)
  }
}

const byRegistryIndex = (a: TutorialPage, b: TutorialPage): number =>
  (registryBits[a.data.id] ?? Number.MAX_SAFE_INTEGER) - (registryBits[b.data.id] ?? Number.MAX_SAFE_INTEGER)

export const loadTutorialIndex = (): TutorialIndex => {
  const pages = tutorialSource.getPages()
  assertRegistryPagesConsistent(pages)
  const lessons = pages.toSorted(byRegistryIndex).map(metaOf)
  const parts: TutorialPart[] = []
  for (const lesson of lessons) {
    let part = parts.find((candidate) => candidate.part === lesson.part)
    if (!part) {
      part = {part: lesson.part, title: lesson.partTitle, lessonIds: []}
      parts.push(part)
    }
    part.lessonIds.push(lesson.id)
  }
  const firstLessonId = lessons[0]?.id ?? ''
  if (firstLessonId === '') throw new Error('tutorial registry: no lessons resolved; firstLessonId is empty')
  return {lessons, parts, firstLessonId}
}

const readReplay = (dir: string): {fixture: ReplayFixture} | null => {
  const key = Object.keys(rawReplay).find(
    (candidate) => dirOfKey(candidate) === dir && candidate.endsWith('/replay/fixture.json'),
  )
  if (!key) return null
  const parsed = replayFixtureSchema.safeParse(JSON.parse(rawReplay[key] ?? ''))
  if (!parsed.success) {
    throw new Error(`lesson replay ${dir}: replay/fixture.json failed validation: ${parsed.error.message}`)
  }
  return {fixture: parsed.data}
}

const lessonDataOf = (page: TutorialPage): TutorialLessonData => {
  const dir = dirOf(page)
  const data = page.data
  const dirFiles = filesByDir.get(dir)
  const dirSolutions = solutionsByDir.get(dir)
  const files: TutorialLessonFile[] = data.files.map((file) => {
    const content = dirFiles?.get(file.name)
    if (content === undefined) throw new Error(`lesson ${data.id}: files/${file.name} is missing`)
    return {name: file.name, language: file.language, content}
  })
  const isReplay = data.engine === 'replay'
  const solution: Record<string, string> = {}
  if (!isReplay) {
    for (const file of data.files) {
      const content = dirSolutions?.get(file.name)
      if (content === undefined) throw new Error(`lesson ${data.id}: solution/${file.name} is missing`)
      solution[file.name] = content
    }
  }
  const replay = isReplay ? readReplay(dir) : null
  return tutorialFixturePayloadSchema.parse({
    files,
    checks: data.checks,
    solution,
    replay,
  }) as TutorialLessonData
}

const metadataOf = (page: TutorialPage): TutorialRouteMetadata =>
  tutorialRouteMetadataSchema.parse({
    id: page.data.id,
    part: page.data.part,
    partTitle: page.data.partTitle,
    order: page.data.order,
    title: page.data.title,
    objective: page.data.objective,
    engine: page.data.engine,
    completeOnVisit: page.data.checks.length === 0,
  })

export const loadLessonBundle = (lessonId: string): LessonBundle | null => {
  const page = tutorialSource.getPages().find((candidate) => candidate.data.id === lessonId)
  if (!page) return null
  const lessonData = lessonDataOf(page)
  const staticData: TutorialStaticData = {
    title: promptFileName(lessonData.files),
    files: lessonData.files.map((file) => ({name: file.name, language: file.language, content: file.content})),
  }
  return {metadata: metadataOf(page), path: page.path, staticData, lessonData}
}
