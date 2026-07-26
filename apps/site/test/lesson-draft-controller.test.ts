import {describe, expect, it, vi} from 'vitest'
import {
  canonicalFragment,
  commitDraftWrite,
  completionEdge,
  decodeSeed,
  editedSinceSolve,
  filesEqual,
  resetSolveEdge,
  solveEdge,
  storeFragment,
} from '../src/lib/lesson-draft/controller-core'
import {createTutorialDraftStore, type LessonDraftConfig} from '../src/lib/lesson-draft/draft-store'
import {decodeProgress} from '../src/lib/state-codecs/p-codec'
import type {ProgressRegistry} from '../src/lib/state-codecs/registry'

const registry: ProgressRegistry = {
  version: 1,
  bits: {'what-is-a-prompt': 0, frontmatter: 1, 'name-your-module': 2, 'the-body-is-the-spec': 3},
}

const E1_COMPRESSED = 'N4IgbiBcCMA0IBsCmBnFB7AdlEAzATlgC4C2AhkUUviPLgJbIpSjn2YB0mZADgjiXQATAK7JIAAiFJBAHWwBfBUA'

const config = (): LessonDraftConfig => ({
  defaults: {'main.napl': 'start\n'},
  defaultActiveFile: 'main.napl',
  promptName: 'main.napl',
  completeOnVisit: false,
  solution: {'main.napl': 'solved\n'},
  checks: [],
})

describe('filesEqual', () => {
  it('treats identical records as equal', () => {
    expect(filesEqual({a: '1', b: '2'}, {a: '1', b: '2'})).toBe(true)
  })

  it('detects a differing value', () => {
    expect(filesEqual({a: '1'}, {a: '2'})).toBe(false)
  })

  it('detects a differing key set', () => {
    expect(filesEqual({a: '1'}, {a: '1', b: '2'})).toBe(false)
  })
})

describe('canonicalFragment shape', () => {
  it('emits the empty string when files and active file match the defaults', () => {
    expect(
      canonicalFragment({
        lessonId: 'frontmatter',
        files: {'main.napl': 'module: demo\n'},
        defaults: {'main.napl': 'module: demo\n'},
        activeFile: 'main.napl',
        defaultActiveFile: 'main.napl',
      }),
    ).toBe('')
  })

  it('re-emits the pinned canonical fragment when files diverge from defaults', () => {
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

  it('round-trips its own canonical output back to the same files', () => {
    const fragment = canonicalFragment({
      lessonId: 'frontmatter',
      files: {'main.napl': 'edited\n'},
      defaults: {'main.napl': 'start\n'},
      activeFile: 'main.napl',
      defaultActiveFile: 'main.napl',
    })
    const decoded = decodeSeed({hash: fragment, lessonId: 'frontmatter', allowedFiles: ['main.napl']})
    expect(decoded?.files['main.napl']).toBe('edited\n')
  })
})

describe('decodeSeed lesson matching', () => {
  it('accepts a fragment whose lesson matches the route', () => {
    const decoded = decodeSeed({hash: `draft/${E1_COMPRESSED}`, lessonId: 'frontmatter', allowedFiles: ['main.napl']})
    expect(decoded?.lesson).toBe('frontmatter')
  })

  it('rejects a fragment decoded for a different lesson', () => {
    expect(
      decodeSeed({hash: `draft/${E1_COMPRESSED}`, lessonId: 'name-your-module', allowedFiles: ['main.napl']}),
    ).toBeNull()
  })
})

describe('commitDraftWrite ownership check', () => {
  it('drops a stale scheduled write when the captured lesson no longer matches the router', () => {
    const navigate = vi.fn()
    const wrote = commitDraftWrite(
      {capturedLessonId: 'frontmatter', currentLessonId: 'name-your-module', hash: 'draft/x'},
      navigate,
    )
    expect(wrote).toBe(false)
    expect(navigate).not.toHaveBeenCalled()
  })

  it('performs the write when the captured lesson still owns the route', () => {
    const navigate = vi.fn()
    const wrote = commitDraftWrite(
      {capturedLessonId: 'frontmatter', currentLessonId: 'frontmatter', hash: 'draft/x'},
      navigate,
    )
    expect(wrote).toBe(true)
    expect(navigate).toHaveBeenCalledWith('draft/x')
  })
})

describe('progress edges into p', () => {
  it('emits the completed bit and reports a change on the first completion', () => {
    const edge = completionEdge(decodeProgress('1..', registry), 'frontmatter', registry)
    expect(edge.changed).toBe(true)
    expect(edge.param).toBe('1.Ag.')
  })

  it('reports no change when the lesson is already completed', () => {
    const edge = completionEdge(decodeProgress('1.Ag.', registry), 'frontmatter', registry)
    expect(edge.changed).toBe(false)
    expect(edge.param).toBe('1.Ag.')
  })

  it('sets the solved bit independently of completion', () => {
    const edge = solveEdge(decodeProgress('1.Ag.', registry), 'frontmatter', registry)
    expect(edge.changed).toBe(true)
    expect(edge.param).toBe('1.Ag.Ag')
  })

  it('clears only the solved bit on reset and preserves completion', () => {
    const edge = resetSolveEdge(decodeProgress('1.Ag.Ag', registry), 'frontmatter', registry)
    expect(edge.changed).toBe(true)
    expect(edge.param).toBe('1.Ag.')
  })
})

describe('progress edges preserve carried unknown bits', () => {
  it('keeps the carried completed bit while adding a completion', () => {
    const edge = completionEdge(decodeProgress('1.CAQ.', registry), 'what-is-a-prompt', registry)
    expect(edge.changed).toBe(true)
    expect(edge.param).toBe('1.CQQ.')
  })

  it('keeps both carried bitfields while adding a solve', () => {
    const edge = solveEdge(decodeProgress('1.CAQ.CAQ', registry), 'what-is-a-prompt', registry)
    expect(edge.changed).toBe(true)
    expect(edge.param).toBe('1.CAQ.CQQ')
  })

  it('keeps the carried solved bit while clearing only the reset lesson bit', () => {
    const edge = resetSolveEdge(decodeProgress('1.CAQ.AQQ', registry), 'what-is-a-prompt', registry)
    expect(edge.changed).toBe(true)
    expect(edge.param).toBe('1.CAQ.AAQ')
  })

  it('re-encodes an unchanged completion edge byte-for-byte with its carry', () => {
    const edge = completionEdge(decodeProgress('1.CAQ.', registry), 'the-body-is-the-spec', registry)
    expect(edge.changed).toBe(false)
    expect(edge.param).toBe('1.CAQ.')
  })
})

describe('editedSinceSolve', () => {
  it('is true when the lesson was never solved', () => {
    expect(editedSinceSolve({'main.napl': 'x'}, {'main.napl': 'x'}, false)).toBe(true)
  })

  it('is false when solved and files still match the solution', () => {
    expect(editedSinceSolve({'main.napl': 'x'}, {'main.napl': 'x'}, true)).toBe(false)
  })

  it('is true when solved but files have drifted from the solution', () => {
    expect(editedSinceSolve({'main.napl': 'y'}, {'main.napl': 'x'}, true)).toBe(true)
  })
})

describe('draft store', () => {
  it('seeds a lesson once and ignores a second seed', () => {
    const store = createTutorialDraftStore()
    const first = store.seed('frontmatter', {
      config: config(),
      files: {'main.napl': 'a\n'},
      activeFile: 'main.napl',
      solved: false,
    })
    store.seed('frontmatter', {config: config(), files: {'main.napl': 'b\n'}, activeFile: 'main.napl', solved: false})
    expect(store.getSnapshot('frontmatter')).toBe(first)
    expect(store.getSnapshot('frontmatter')?.files['main.napl']).toBe('a\n')
  })

  it('keeps a stable snapshot reference until the lesson mutates', () => {
    const store = createTutorialDraftStore()
    store.seed('frontmatter', {config: config(), files: {'main.napl': 'a\n'}, activeFile: 'main.napl', solved: false})
    const before = store.getSnapshot('frontmatter')
    store.setFile('name-your-module', 'main.napl', 'zzz')
    expect(store.getSnapshot('frontmatter')).toBe(before)
  })

  it('produces a new snapshot reference when the lesson mutates', () => {
    const store = createTutorialDraftStore()
    store.seed('frontmatter', {config: config(), files: {'main.napl': 'a\n'}, activeFile: 'main.napl', solved: false})
    const before = store.getSnapshot('frontmatter')
    store.setFile('frontmatter', 'main.napl', 'edited')
    expect(store.getSnapshot('frontmatter')).not.toBe(before)
    expect(store.getSnapshot('frontmatter')?.files['main.napl']).toBe('edited')
  })

  it('notifies subscribers on mutation', () => {
    const store = createTutorialDraftStore()
    const listener = vi.fn()
    store.subscribe(listener)
    store.seed('frontmatter', {config: config(), files: {'main.napl': 'a\n'}, activeFile: 'main.napl', solved: false})
    store.setFile('frontmatter', 'main.napl', 'edited')
    expect(listener).toHaveBeenCalled()
  })

  it('marks solved with the solution as baseline and reports the store fragment', () => {
    const store = createTutorialDraftStore()
    store.seed('frontmatter', {
      config: config(),
      files: {'main.napl': 'start\n'},
      activeFile: 'main.napl',
      solved: false,
    })
    expect(storeFragment(store, 'frontmatter')).toBe('')
    store.setSolved('frontmatter', {'main.napl': 'solved\n'})
    expect(store.getSnapshot('frontmatter')?.solved).toBe(true)
    expect(store.getSnapshot('frontmatter')?.baseline).toEqual({'main.napl': 'solved\n'})
    expect(storeFragment(store, 'frontmatter')).not.toBe('')
  })

  it('resets files to defaults and clears the solved flag', () => {
    const store = createTutorialDraftStore()
    store.seed('frontmatter', {
      config: config(),
      files: {'main.napl': 'start\n'},
      activeFile: 'main.napl',
      solved: false,
    })
    store.setSolved('frontmatter', {'main.napl': 'solved\n'})
    store.reset('frontmatter')
    expect(store.getSnapshot('frontmatter')?.solved).toBe(false)
    expect(store.getSnapshot('frontmatter')?.files['main.napl']).toBe('start\n')
    expect(store.getSnapshot('frontmatter')?.baseline).toBeNull()
  })

  it('starts with no seeded lessons so SSR reads render the loading fallback', () => {
    const store = createTutorialDraftStore()
    expect(store.getState().lessons.size).toBe(0)
    expect(store.getSnapshot('frontmatter')).toBeUndefined()
  })
})

describe('draft store reseed', () => {
  it('applies an incoming fragment over an already-seeded lesson', () => {
    const store = createTutorialDraftStore()
    store.seed('frontmatter', {
      config: config(),
      files: {'main.napl': 'start\n'},
      activeFile: 'main.napl',
      solved: false,
    })
    store.applySeed('frontmatter', {files: {'main.napl': 'incoming\n'}, activeFile: 'main.napl'})
    expect(store.getSnapshot('frontmatter')?.files['main.napl']).toBe('incoming\n')
  })

  it('preserves the solved flag and baseline across a reseed', () => {
    const store = createTutorialDraftStore()
    store.seed('frontmatter', {
      config: config(),
      files: {'main.napl': 'start\n'},
      activeFile: 'main.napl',
      solved: false,
    })
    store.setSolved('frontmatter', {'main.napl': 'solved\n'})
    store.applySeed('frontmatter', {files: {'main.napl': 'incoming\n'}, activeFile: 'main.napl'})
    expect(store.getSnapshot('frontmatter')?.solved).toBe(true)
    expect(store.getSnapshot('frontmatter')?.baseline).toEqual({'main.napl': 'solved\n'})
    expect(store.getSnapshot('frontmatter')?.files['main.napl']).toBe('incoming\n')
  })

  it('is a no-op when the lesson was never seeded, keeping seed-once for the mount path', () => {
    const store = createTutorialDraftStore()
    store.applySeed('frontmatter', {files: {'main.napl': 'incoming\n'}, activeFile: 'main.napl'})
    expect(store.getSnapshot('frontmatter')).toBeUndefined()
  })

  it('replaces the replay history a reseed carries', () => {
    const store = createTutorialDraftStore()
    store.seed('frontmatter', {
      config: config(),
      files: {'main.napl': 'start\n'},
      activeFile: 'main.napl',
      solved: false,
    })
    store.applySeed('frontmatter', {
      files: {'main.napl': 'start\n'},
      activeFile: 'main.napl',
      replay: [{edgeId: 'e1', commandId: 'gen', targetNodeId: 'n1'}],
    })
    expect(store.getSnapshot('frontmatter')?.replay).toEqual([{edgeId: 'e1', commandId: 'gen', targetNodeId: 'n1'}])
  })
})
