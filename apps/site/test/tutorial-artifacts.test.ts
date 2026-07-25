import {readFileSync, readdirSync} from 'node:fs'
import {dirname, join, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'
import {describe, expect, it} from 'vitest'
import {tutorialLessons} from '../src/lib/tutorial-index.gen'
import {tutorialFixturePayloadSchema, type TutorialFixturePayload} from '../src/lib/tutorial-schema'

const here = dirname(fileURLToPath(import.meta.url))
const fixturesDir = resolve(here, '../src/fixtures/tutorial')

const readFixture = (id: string): TutorialFixturePayload => {
  const raw: unknown = JSON.parse(readFileSync(join(fixturesDir, `${id}.json`), 'utf8'))
  return tutorialFixturePayloadSchema.parse(raw)
}

const fixtureIds = (): string[] =>
  readdirSync(fixturesDir)
    .filter((name) => name.endsWith('.json'))
    .map((name) => name.slice(0, -'.json'.length))

describe('generated tutorial artifacts join integrity', () => {
  it('gives every catalog lesson exactly one fixture file', () => {
    for (const lesson of tutorialLessons) {
      const matches = fixtureIds().filter((id) => id === lesson.id)
      expect(matches, `catalog id ${lesson.id}`).toEqual([lesson.id])
    }
  })

  it('leaves no orphan fixture without a catalog lesson', () => {
    const catalogIds = new Set(tutorialLessons.map((lesson) => lesson.id))
    for (const id of fixtureIds()) {
      expect(catalogIds.has(id), `orphan fixture ${id}`).toBe(true)
    }
  })

  it('agrees on replay presence between the catalog engine and the fixture payload', () => {
    for (const lesson of tutorialLessons) {
      const fixture = readFixture(lesson.id)
      expect(fixture.replay !== null, `replay presence for ${lesson.id}`).toBe(lesson.engine === 'replay')
    }
  })

  it('emits exactly the narrowed payload shape with no metadata leakage', () => {
    for (const id of fixtureIds()) {
      const fixture = readFixture(id)
      expect(Object.keys(fixture).toSorted()).toEqual(['checks', 'files', 'replay', 'solution'])
    }
  })
})
