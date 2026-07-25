import {describe, expect, it} from 'vitest'
import browserCollections from '../.source/browser.ts'
import {tutorialLessons} from '../src/lib/tutorial-index.gen'

const normalizeBrowserKey = (key: string): string => (key.startsWith('./') ? key.slice(2) : key)

const browserGlobKeys = (): string[] =>
  Object.keys(browserCollections.tutorial.raw)
    .map(normalizeBrowserKey)
    .toSorted((a, b) => a.localeCompare(b))

const serverLoaderPaths = (): string[] =>
  tutorialLessons.map((lesson) => `${lesson.slug.join('/')}.mdx`).toSorted((a, b) => a.localeCompare(b))

describe('tutorial browser loader path parity', () => {
  it('matches every server loader path to a browser collection glob key', () => {
    const keys = new Set(browserGlobKeys())
    for (const path of serverLoaderPaths()) {
      expect(keys.has(path), `server loader path ${path} has no browser glob key`).toBe(true)
    }
  })

  it('backs every browser collection glob key with a server loader path', () => {
    const paths = new Set(serverLoaderPaths())
    for (const key of browserGlobKeys()) {
      expect(paths.has(key), `browser glob key ${key} has no server loader path`).toBe(true)
    }
  })

  it('leaves no orphan on either side of the join', () => {
    expect(browserGlobKeys()).toEqual(serverLoaderPaths())
  })
})
