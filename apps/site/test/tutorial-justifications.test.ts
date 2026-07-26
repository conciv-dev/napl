import {readFileSync, readdirSync} from 'node:fs'
import {join, resolve} from 'node:path'
import {describe, expect, it} from 'vitest'
import {frontmatter} from 'fumadocs-core/content/md/frontmatter'
import {lessonFrontmatterSchema} from '../src/lib/tutorial-schema'

const contentDir = resolve(import.meta.dirname, '../content/tutorial')

const lessonDirs = (): string[] =>
  readdirSync(contentDir, {withFileTypes: true})
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .toSorted((a, b) => a.localeCompare(b))

const isRecord = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value)

const rawChecks = (dir: string): Record<string, unknown>[] => {
  const source = readFileSync(join(contentDir, dir, 'lesson.mdx'), 'utf8')
  const data = frontmatter(source).data
  const checks = isRecord(data) && Array.isArray(data.checks) ? data.checks : []
  return checks.filter(isRecord)
}

const promptContainsChecks = (checks: Record<string, unknown>[]): Record<string, unknown>[] =>
  checks.filter((check) => check.kind === 'prompt-contains')

describe('tutorial prompt-contains checks carry a build-only justification', () => {
  it('has at least one prompt-contains check across the curriculum to guard', () => {
    const total = lessonDirs().reduce((sum, dir) => sum + promptContainsChecks(rawChecks(dir)).length, 0)
    expect(total).toBeGreaterThan(0)
  })

  for (const dir of lessonDirs()) {
    it(`every prompt-contains check in ${dir} states a string justification in source`, () => {
      for (const check of promptContainsChecks(rawChecks(dir))) {
        expect(typeof check.justification, `check "${String(check.id)}" in ${dir}`).toBe('string')
        expect((check.justification as string).length).toBeGreaterThan(0)
      }
    })

    it(`the parsed payload for ${dir} strips the justification the schema does not carry`, () => {
      const source = readFileSync(join(contentDir, dir, 'lesson.mdx'), 'utf8')
      const parsed = lessonFrontmatterSchema.parse(frontmatter(source).data)
      for (const check of parsed.checks) {
        expect(check).not.toHaveProperty('justification')
      }
    })
  }
})
