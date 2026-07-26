import {describe, expect, expectTypeOf, it} from 'vitest'
import {frontmatter} from 'fumadocs-core/content/md/frontmatter'
import {lessonFrontmatterSchema} from '../src/lib/tutorial-schema'
import type {tutorialSource} from '../src/lib/tutorial-source'

const VALID = `---
title: Sample
description: A sample lesson.
id: sample
part: 1
partTitle: Part one
order: 2
objective: Do the thing.
engine: none
files:
  - name: greeting.napl
    language: napl
checks: []
---

Body prose.
`

type StandardPathSegment = PropertyKey | {key: PropertyKey}
type StandardIssue = {message: string; path?: ReadonlyArray<StandardPathSegment>}

const normalizePath = (path: ReadonlyArray<StandardPathSegment> | undefined): string =>
  (path ?? []).map((segment) => String(typeof segment === 'object' ? segment.key : segment)).join('.')

const normalizeIssues = (issues: ReadonlyArray<StandardIssue>): Array<{path: string; message: string}> =>
  issues
    .map((issue) => ({path: normalizePath(issue.path), message: issue.message}))
    .toSorted((a, b) => `${a.path}:${a.message}`.localeCompare(`${b.path}:${b.message}`))

const builderValidate = (source: string): ReturnType<typeof lessonFrontmatterSchema.safeParse> => {
  const {data} = frontmatter(source)
  return lessonFrontmatterSchema.safeParse(data)
}

const collectionValidate = async (source: string) => {
  const {data} = frontmatter(source)
  return lessonFrontmatterSchema['~standard'].validate(data)
}

const expectEnforcementParity = async (source: string): Promise<void> => {
  const builder = builderValidate(source)
  const collection = await collectionValidate(source)
  expect(builder.success).toBe(collection.issues === undefined)
  if (collection.issues) {
    expect(builder.success).toBe(false)
    if (builder.success) return
    expect(normalizeIssues(collection.issues)).toEqual(normalizeIssues(builder.error.issues))
    return
  }
  expect(builder.success).toBe(true)
  if (!builder.success) return
  expect(collection.value).toEqual(builder.data)
}

describe('shared frontmatter corpus: builder and collection agree on parsed values and errors', () => {
  it('accepts a valid document with identical parsed values on both paths', async () => {
    const {data, content} = frontmatter(VALID)
    expect(data).toMatchObject({
      title: 'Sample',
      description: 'A sample lesson.',
      id: 'sample',
      part: 1,
      partTitle: 'Part one',
      order: 2,
      objective: 'Do the thing.',
      engine: 'none',
      files: [{name: 'greeting.napl', language: 'napl'}],
      checks: [],
    })
    expect(content.trim()).toBe('Body prose.')
    await expectEnforcementParity(VALID)
  })

  it('throws in the shared parser on malformed YAML between the delimiters, on both paths', async () => {
    const malformed = '---\ntitle: Sample\nobjective: [unclosed\n---\nbody\n'
    expect(() => builderValidate(malformed)).toThrow()
    await expect(collectionValidate(malformed)).rejects.toThrow()
  })

  it('treats a leading byte order mark as no frontmatter, which both paths reject alike', async () => {
    const withBom = `﻿${VALID}`
    const {data, content} = frontmatter(withBom)
    expect(data).toEqual({})
    expect(content).toBe(withBom)
    await expectEnforcementParity(withBom)
  })

  it('reads carriage-return line delimiters identically to newline delimiters, on both paths', async () => {
    const crlf = VALID.replace(/\n/g, '\r\n')
    expect(frontmatter(crlf).data).toEqual(frontmatter(VALID).data)
    await expectEnforcementParity(crlf)
  })

  it('rejects an empty document identically on both paths', async () => {
    const {data, matter, content} = frontmatter('')
    expect(data).toEqual({})
    expect(matter).toBe('')
    expect(content).toBe('')
    await expectEnforcementParity('')
  })
})

const hazardFrontmatter = `---
title: 'Fix this: a colon in the title'
description: 'A hash # inside a value, and an apostrophe: it''s fine'
id: hazards
part: 1
partTitle: Part one
order: 1
objective: 'Contains a colon: and a # hash and it''s got an apostrophe'
engine: none
files:
  - name: greeting.napl
    language: napl
checks:
  - kind: prompt-contains
    id: matches-digits
    label: Prompt matches a digit run
    pattern: '^\\d+$'
    target: greeting.napl
    justification: 'A regex pattern with metacharacters must survive serialization.'
notes: |
  A multiline note.
  Second line with a colon: still fine.
  Third line with a # hash.
---

Body.
`

describe('YAML hazard regression fixtures', () => {
  it('round-trips colon, hash, apostrophe, regex, and multiline values through parser and schema', () => {
    const {data} = frontmatter(hazardFrontmatter)
    const parsed = lessonFrontmatterSchema.safeParse(data)
    expect(parsed.success, JSON.stringify(parsed.error?.issues)).toBe(true)
    if (!parsed.success) return
    expect(parsed.data.title).toBe('Fix this: a colon in the title')
    expect(parsed.data.description).toBe("A hash # inside a value, and an apostrophe: it's fine")
    expect(parsed.data.objective).toBe("Contains a colon: and a # hash and it's got an apostrophe")
    const check = parsed.data.checks[0]
    expect(check?.kind).toBe('prompt-contains')
    if (check?.kind === 'prompt-contains') expect(check.pattern).toBe('^\\d+$')
    expect(parsed.data.notes).toContain('Second line with a colon: still fine.')
    expect(parsed.data.notes).toContain('Third line with a # hash.')
  })

  it('strips the build-only justification from the parsed check', () => {
    const {data} = frontmatter(hazardFrontmatter)
    const parsed = lessonFrontmatterSchema.parse(data)
    expect(parsed.checks[0]).not.toHaveProperty('justification')
  })
})

type LessonPage = NonNullable<ReturnType<typeof tutorialSource.getPage>>
type LessonPageData = LessonPage['data']

describe('custom frontmatter fields are typed on page.data', () => {
  it('exposes the manifest fields with their expected types', () => {
    expectTypeOf<LessonPageData>().toHaveProperty('id').toEqualTypeOf<string>()
    expectTypeOf<LessonPageData>().toHaveProperty('part').toEqualTypeOf<number>()
    expectTypeOf<LessonPageData>().toHaveProperty('order').toEqualTypeOf<number>()
    expectTypeOf<LessonPageData>().toHaveProperty('partTitle').toEqualTypeOf<string>()
    expectTypeOf<LessonPageData>().toHaveProperty('objective').toEqualTypeOf<string>()
    expectTypeOf<LessonPageData>().toHaveProperty('engine').toEqualTypeOf<'none' | 'replay' | 'live'>()
    expectTypeOf<LessonPageData>().toHaveProperty('checks')
  })
})
