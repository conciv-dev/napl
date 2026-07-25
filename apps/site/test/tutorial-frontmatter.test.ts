import {spawnSync} from 'node:child_process'
import {mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {dirname, join, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'
import {describe, expect, expectTypeOf, it} from 'vitest'
import {frontmatter} from 'fumadocs-core/content/md/frontmatter'
import {lessonFrontmatterSchema} from '../src/lib/tutorial-schema'
import type {tutorialSource} from '../src/lib/tutorial-source'

const here = dirname(fileURLToPath(import.meta.url))
const siteRoot = resolve(here, '..')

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

const runBuildOn = (lessonMdx: string): {code: number; output: string} => {
  const root = mkdtempSync(join(tmpdir(), 'tutorial-frontmatter-'))
  try {
    const lessonDir = join(root, 'content', 'broken')
    mkdirSync(join(lessonDir, 'files'), {recursive: true})
    mkdirSync(join(lessonDir, 'solution'), {recursive: true})
    writeFileSync(join(lessonDir, 'lesson.mdx'), lessonMdx)
    writeFileSync(join(lessonDir, 'files/greeting.napl'), '---\nmodule: greeting\n---\nstarter\n')
    writeFileSync(join(lessonDir, 'solution/greeting.napl'), '---\nmodule: greeting\n---\nsolution\n')
    const out = join(root, 'out')
    mkdirSync(out, {recursive: true})
    const proc = spawnSync('node', ['--experimental-strip-types', 'scripts/build-tutorial.ts'], {
      cwd: siteRoot,
      encoding: 'utf8',
      env: {
        ...process.env,
        TUTORIAL_CONTENT_DIR: join(root, 'content'),
        TUTORIAL_FIXTURES_DIR: join(out, 'fixtures'),
        TUTORIAL_INDEX_FILE: join(out, 'index.gen.ts'),
      },
    })
    return {code: proc.status ?? 1, output: `${proc.stdout ?? ''}${proc.stderr ?? ''}`}
  } finally {
    rmSync(root, {recursive: true, force: true})
  }
}

const MISSING_PART = `---
title: Broken
id: broken
partTitle: Part one
order: 1
objective: Missing the part field.
engine: none
files:
  - name: greeting.napl
    language: napl
checks: []
---

Body.
`

const LEFTOVER_MANIFEST = `---
title: Broken
id: broken
part: 1
partTitle: Part one
order: 1
objective: Has a leftover manifest alongside it.
engine: none
files:
  - name: greeting.napl
    language: napl
checks: []
---

Body.
`

describe('build tutorial frontmatter enforcement', () => {
  it('fails the build when a required frontmatter field is missing', () => {
    const result = runBuildOn(MISSING_PART)
    expect(result.code).toBe(1)
    expect(result.output).toContain('frontmatter is invalid')
  })

  it('hard-errors when a legacy manifest.yaml remains beside the lesson', () => {
    const root = mkdtempSync(join(tmpdir(), 'tutorial-manifest-tripwire-'))
    try {
      const lessonDir = join(root, 'content', 'broken')
      mkdirSync(join(lessonDir, 'files'), {recursive: true})
      mkdirSync(join(lessonDir, 'solution'), {recursive: true})
      writeFileSync(join(lessonDir, 'lesson.mdx'), LEFTOVER_MANIFEST)
      writeFileSync(join(lessonDir, 'manifest.yaml'), 'id: broken\n')
      writeFileSync(join(lessonDir, 'files/greeting.napl'), '---\nmodule: greeting\n---\nstarter\n')
      writeFileSync(join(lessonDir, 'solution/greeting.napl'), '---\nmodule: greeting\n---\nsolution\n')
      const out = join(root, 'out')
      mkdirSync(out, {recursive: true})
      const proc = spawnSync('node', ['--experimental-strip-types', 'scripts/build-tutorial.ts'], {
        cwd: siteRoot,
        encoding: 'utf8',
        env: {
          ...process.env,
          TUTORIAL_CONTENT_DIR: join(root, 'content'),
          TUTORIAL_FIXTURES_DIR: join(out, 'fixtures'),
          TUTORIAL_INDEX_FILE: join(out, 'index.gen.ts'),
        },
      })
      expect(proc.status).toBe(1)
      expect(`${proc.stdout ?? ''}${proc.stderr ?? ''}`).toContain('manifest.yaml is no longer supported')
    } finally {
      rmSync(root, {recursive: true, force: true})
    }
  })
})

const INVALID_ENGINE = `---
title: Broken
description: A broken lesson.
id: broken
part: 1
partTitle: Part one
order: 1
objective: The engine value is not a member of the collection schema enum.
engine: bogus
files:
  - name: greeting.napl
    language: napl
checks: []
---

Body.
`

const runContentBuildOn = (lessonMdx: string): {code: number; output: string} => {
  const root = mkdtempSync(join(tmpdir(), 'tutorial-collection-build-'))
  try {
    symlinkSync(join(siteRoot, 'node_modules'), join(root, 'node_modules'))
    writeFileSync(
      join(root, 'package.json'),
      '{"name": "tutorial-collection-negcheck", "private": true, "type": "module"}\n',
    )
    const lessonDir = join(root, 'content', 'tutorial', '01-lesson')
    mkdirSync(lessonDir, {recursive: true})
    writeFileSync(join(lessonDir, 'lesson.mdx'), lessonMdx)
    const schemaPath = join(siteRoot, 'src/lib/tutorial-schema.ts')
    writeFileSync(
      join(root, 'source.config.ts'),
      `import {defineConfig, defineDocs} from 'fumadocs-mdx/config'\n` +
        `import {lessonFrontmatterSchema} from ${JSON.stringify(schemaPath)}\n` +
        `export const tutorial = defineDocs({dir: 'content/tutorial', docs: {files: ['**/lesson.mdx'], schema: lessonFrontmatterSchema}})\n` +
        `export default defineConfig({})\n`,
    )
    writeFileSync(
      join(root, 'vite.config.ts'),
      `import {defineConfig} from 'vite'\n` +
        `import mdx from 'fumadocs-mdx/vite'\n` +
        `export default defineConfig({logLevel: 'silent', plugins: [mdx()], build: {ssr: true, write: false, rollupOptions: {input: './entry.ts'}}})\n`,
    )
    writeFileSync(
      join(root, 'entry.ts'),
      `const modules = import.meta.glob('./content/tutorial/**/lesson.mdx', {query: {collection: 'tutorial'}, eager: true})\n` +
        `console.log(Object.keys(modules).length)\n`,
    )
    const proc = spawnSync('pnpm', ['exec', 'vite', 'build', root], {cwd: siteRoot, encoding: 'utf8'})
    return {code: proc.status ?? 1, output: `${proc.stdout ?? ''}${proc.stderr ?? ''}`}
  } finally {
    rmSync(root, {recursive: true, force: true})
  }
}

describe('collection content build enforces the same frontmatter schema', () => {
  it('compiles a valid lesson through the fumadocs content pipeline', () => {
    const result = runContentBuildOn(VALID)
    expect(result.code, result.output).toBe(0)
  }, 120_000)

  it('fails the fumadocs content build from collection schema validation on invalid frontmatter', () => {
    const result = runContentBuildOn(INVALID_ENGINE)
    expect(result.code, result.output).not.toBe(0)
    expect(result.output).toContain('invalid frontmatter')
    expect(result.output).toContain('01-lesson/lesson.mdx')
    expect(result.output).toContain('engine')
    expect(result.output).toContain('transformFrontmatter')
  }, 120_000)
})
