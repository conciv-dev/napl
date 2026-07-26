import {describe, expect, it} from 'vitest'
import {createReplayPlayer, type ReplayFixture} from '@napl-lang/editor'
import {replayPreview} from '../src/lib/replay-preview'
import {replayHistory, serializeReplayHistory} from '../src/lib/replay-restore'
import type {PlayedEntry} from '../src/lib/state-codecs/draft-codec'
import {createTutorialDraftStore, type LessonDraftConfig} from '../src/lib/lesson-draft/draft-store'
import {storeFragment} from '../src/lib/lesson-draft/controller-core'
import {createReplayPlaygroundStore} from '../src/components/replay/replay-playground-store'

const fixture: ReplayFixture = replayPreview.fixture

const config = (): LessonDraftConfig => ({
  defaults: {'greeting.napl': 'starter\n'},
  defaultActiveFile: 'greeting.napl',
  promptName: 'greeting.napl',
  completeOnVisit: false,
  solution: {'greeting.napl': 'starter\n'},
  checks: [],
})

function playedFromRealRun(): PlayedEntry[] {
  const player = createReplayPlayer(fixture)
  const startEdge = fixture.edges.find((edge) => edge.preCommandNodeId === player.currentNodeId())
  if (!startEdge) throw new Error('fixture has no edge playable from the start node')
  const outcome = player.runCommand(startEdge.commandId, startEdge.args)
  expect(outcome.matched).toBe(true)
  return serializeReplayHistory(player.played())
}

describe('replay mutation lands in the draft store as serialized entries', () => {
  it('serializes a played run and records it through setReplay', () => {
    const playground = createReplayPlaygroundStore(fixture)
    const startEdge = fixture.edges.find((edge) => edge.preCommandNodeId === fixture.startNodeId)
    if (!startEdge) throw new Error('fixture has no edge playable from the start node')
    playground.runCommand(startEdge.commandId, startEdge.args)

    const entries = serializeReplayHistory(playground.getSnapshot().player.played)
    expect(entries.length).toBeGreaterThan(0)

    const store = createTutorialDraftStore()
    store.seed('replay-lesson', {
      config: config(),
      files: {'greeting.napl': 'starter\n'},
      activeFile: 'greeting.napl',
      solved: false,
    })
    store.setReplay('replay-lesson', entries)

    expect(store.getSnapshot('replay-lesson')?.replay).toEqual(entries)
    expect(storeFragment(store, 'replay-lesson')).toMatch(/^draft\//)
  })
})

describe('seeded replay history reaches the restore call with exact args', () => {
  it('positions the seeded playground player to the replayed end state', () => {
    const played = playedFromRealRun()
    const expectedFiles = replayHistory(fixture, played).player.files()

    const playground = createReplayPlaygroundStore(fixture, played)

    expect(playground.getSnapshot().player.files).toEqual(expectedFiles)
    expect(serializeReplayHistory(playground.getSnapshot().player.played)).toEqual(played)
  })

  it('falls back to a fresh workspace when the seeded history is incoherent', () => {
    const bogus: PlayedEntry[] = [{edgeId: 'not-a-real-edge', commandId: 'gen', targetNodeId: 'nowhere'}]
    const playground = createReplayPlaygroundStore(fixture, bogus)
    const fresh = createReplayPlaygroundStore(fixture)

    expect(playground.getSnapshot().player.files).toEqual(fresh.getSnapshot().player.files)
    expect(playground.getSnapshot().player.played).toEqual([])
  })
})
