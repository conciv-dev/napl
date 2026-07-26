import {describe, expect, it, vi} from 'vitest'
import type {PlayedEdge} from '@napl-lang/editor'
import {
  MAX_URL_LENGTH,
  canonicalFragment,
  decodeSeed,
  draftExceedsUrlLimit,
  draftUrlLength,
  storeFragment,
} from '../src/lib/lesson-draft/controller-core'
import {createTutorialDraftStore, type LessonDraftConfig} from '../src/lib/lesson-draft/draft-store'
import {serializeReplayHistory} from '../src/lib/replay-restore'

const E1_COMPRESSED = 'N4IgbiBcCMA0IBsCmBnFB7AdlEAzATlgC4C2AhkUUviPLgJbIpSjn2YB0mZADgjiXQATAK7JIAAiFJBAHWwBfBUA'

const replayEntries = [
  {edgeId: 'edge-a', commandId: 'gen', targetNodeId: 'node-1'},
  {edgeId: 'edge-b', commandId: 'reconcile', targetNodeId: 'node-2', actionId: 'reconcile-amend'},
]

const config = (): LessonDraftConfig => ({
  defaults: {'main.napl': 'start\n'},
  defaultActiveFile: 'main.napl',
  promptName: 'main.napl',
  completeOnVisit: false,
  solution: {'main.napl': 'solved\n'},
  checks: [],
})

const seededStore = () => {
  const store = createTutorialDraftStore()
  store.seed('frontmatter', {config: config(), files: {'main.napl': 'start\n'}, activeFile: 'main.napl', solved: false})
  return store
}

describe('draftUrlLength', () => {
  it('measures the base alone when the fragment is empty', () => {
    expect(draftUrlLength('https://example.com/tutorial/frontmatter', '')).toBe(40)
  })

  it('adds the hash and one separator character when the fragment is present', () => {
    expect(draftUrlLength('https://example.com/tutorial/frontmatter', 'draft/abc')).toBe(50)
  })
})

describe('draftExceedsUrlLimit boundary', () => {
  it('pins the cap to sixteen kilobytes', () => {
    expect(MAX_URL_LENGTH).toBe(16384)
  })

  it('allows a would-be URL that lands exactly on the cap', () => {
    const base = 'b'.repeat(16000)
    const hash = 'h'.repeat(383)
    expect(draftUrlLength(base, hash)).toBe(16384)
    expect(draftExceedsUrlLimit(base, hash)).toBe(false)
  })

  it('allows a would-be URL one byte under the cap', () => {
    const base = 'b'.repeat(16000)
    const hash = 'h'.repeat(382)
    expect(draftUrlLength(base, hash)).toBe(16383)
    expect(draftExceedsUrlLimit(base, hash)).toBe(false)
  })

  it('rejects a would-be URL one byte over the cap', () => {
    const base = 'b'.repeat(16000)
    const hash = 'h'.repeat(384)
    expect(draftUrlLength(base, hash)).toBe(16385)
    expect(draftExceedsUrlLimit(base, hash)).toBe(true)
  })
})

describe('draft write path skip', () => {
  it('skips the navigate while the store keeps the oversized draft', () => {
    const store = seededStore()
    store.setFile('frontmatter', 'main.napl', 'edited\n')
    expect(store.getSnapshot('frontmatter')?.files['main.napl']).toBe('edited\n')

    const hash = storeFragment(store, 'frontmatter')
    expect(hash).not.toBe('')

    const baseUrl = 'x'.repeat(MAX_URL_LENGTH)
    const navigate = vi.fn()
    if (!draftExceedsUrlLimit(baseUrl, hash)) navigate(hash)

    expect(draftExceedsUrlLimit(baseUrl, hash)).toBe(true)
    expect(navigate).not.toHaveBeenCalled()
    expect(store.getSnapshot('frontmatter')?.files['main.napl']).toBe('edited\n')
  })

  it('emits the navigate when the would-be URL fits under the cap', () => {
    const store = seededStore()
    store.setFile('frontmatter', 'main.napl', 'edited\n')
    const hash = storeFragment(store, 'frontmatter')

    const baseUrl = 'https://example.com/tutorial/frontmatter'
    const navigate = vi.fn()
    if (!draftExceedsUrlLimit(baseUrl, hash)) navigate(hash)

    expect(draftExceedsUrlLimit(baseUrl, hash)).toBe(false)
    expect(navigate).toHaveBeenCalledWith(hash)
  })
})

describe('draft too large hint condition', () => {
  it('is true exactly when the write would be skipped', () => {
    const store = seededStore()
    store.setFile('frontmatter', 'main.napl', 'edited\n')
    const hash = storeFragment(store, 'frontmatter')

    const overBase = 'x'.repeat(MAX_URL_LENGTH)
    const skipOver = draftExceedsUrlLimit(overBase, hash)
    const hintOver = draftExceedsUrlLimit(overBase, storeFragment(store, 'frontmatter'))
    expect(hintOver).toBe(true)
    expect(hintOver).toBe(skipOver)

    const fitBase = 'https://example.com/tutorial/frontmatter'
    const skipFit = draftExceedsUrlLimit(fitBase, hash)
    const hintFit = draftExceedsUrlLimit(fitBase, storeFragment(store, 'frontmatter'))
    expect(hintFit).toBe(false)
    expect(hintFit).toBe(skipFit)
  })
})

describe('canonical fragment replay history', () => {
  it('emits the played log and decodes it back byte-for-byte', () => {
    const input = {
      lessonId: 'frontmatter',
      files: {'main.napl': 'edited\n'},
      defaults: {'main.napl': 'start\n'},
      activeFile: 'main.napl',
      defaultActiveFile: 'main.napl',
      replay: replayEntries,
    }
    const fragment = canonicalFragment(input)
    expect(fragment).toBe(canonicalFragment(input))
    const decoded = decodeSeed({hash: fragment, lessonId: 'frontmatter', allowedFiles: ['main.napl']})
    expect(decoded?.replay?.played).toEqual(replayEntries)
  })

  it('re-emits the pinned replay-free fragment so E1 stays byte-identical', () => {
    expect(
      canonicalFragment({
        lessonId: 'frontmatter',
        files: {'main.napl': 'module: demo\n'},
        defaults: {'main.napl': 'start\n'},
        activeFile: 'main.napl',
        defaultActiveFile: 'main.napl',
      }),
    ).toBe(`draft/${E1_COMPRESSED}`)
  })

  it('emits nothing when files match defaults and no replay is present', () => {
    expect(
      canonicalFragment({
        lessonId: 'frontmatter',
        files: {'main.napl': 'start\n'},
        defaults: {'main.napl': 'start\n'},
        activeFile: 'main.napl',
        defaultActiveFile: 'main.napl',
        replay: [],
      }),
    ).toBe('')
  })
})

describe('store replay retention', () => {
  it('keeps a seeded replay history and re-emits it through storeFragment', () => {
    const store = createTutorialDraftStore()
    store.seed('frontmatter', {
      config: config(),
      files: {'main.napl': 'edited\n'},
      activeFile: 'main.napl',
      solved: false,
      replay: replayEntries,
    })
    expect(store.getSnapshot('frontmatter')?.replay).toEqual(replayEntries)
    const decoded = decodeSeed({
      hash: storeFragment(store, 'frontmatter'),
      lessonId: 'frontmatter',
      allowedFiles: ['main.napl'],
    })
    expect(decoded?.replay?.played).toEqual(replayEntries)
  })

  it('carries engine edges serialized through the single serializer to the fragment', () => {
    const store = seededStore()
    const edges: PlayedEdge[] = [
      {edgeId: 'edge-a', commandId: 'gen', targetNodeId: 'node-1'},
      {edgeId: 'edge-b', commandId: 'reconcile', targetNodeId: 'node-2', actionId: 'reconcile-amend'},
    ]
    const wire = serializeReplayHistory(edges)
    expect(wire).toEqual(replayEntries)
    store.setReplay('frontmatter', wire)
    expect(store.getSnapshot('frontmatter')?.replay).toEqual(replayEntries)
    const decoded = decodeSeed({
      hash: storeFragment(store, 'frontmatter'),
      lessonId: 'frontmatter',
      allowedFiles: ['main.napl'],
    })
    expect(decoded?.replay?.played).toEqual(replayEntries)
  })
})

describe('oversize skip includes the replay payload', () => {
  it('counts the replay bytes so the same base tips over the cap', () => {
    const store = seededStore()
    expect(storeFragment(store, 'frontmatter')).toBe('')
    store.setReplay('frontmatter', [
      {edgeId: 'edge-a', commandId: 'gen', targetNodeId: 'node-1'},
      {edgeId: 'edge-b', commandId: 'reconcile', targetNodeId: 'node-2', actionId: 'reconcile-amend'},
    ])
    const withReplay = storeFragment(store, 'frontmatter')
    expect(withReplay.length).toBeGreaterThan(0)

    const base = 'x'.repeat(MAX_URL_LENGTH - withReplay.length)
    expect(draftExceedsUrlLimit(base, '')).toBe(false)
    expect(draftExceedsUrlLimit(base, withReplay)).toBe(true)
  })
})
