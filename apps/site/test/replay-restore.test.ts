import {describe, expect, it} from 'vitest'
import {createReplayPlayer, type ReplayFixture} from '@napl-lang/editor'
import {replayPreview} from '../src/lib/replay-preview'
import type {PlayedEntry} from '../src/lib/state-codecs/draft-codec'
import {replayHistory, restoreReplayThroughController, serializeReplayHistory} from '../src/lib/replay-restore'

const fixture: ReplayFixture = replayPreview.fixture

type ControllerCall = ['setFile', string, string] | ['setActiveFile', string]

function recordingTarget(): {
  calls: ControllerCall[]
  setFile: (n: string, c: string) => void
  setActiveFile: (n: string) => void
} {
  const calls: ControllerCall[] = []
  return {
    calls,
    setFile: (name, content) => calls.push(['setFile', name, content]),
    setActiveFile: (name) => calls.push(['setActiveFile', name]),
  }
}

function playedFromRealRun(): PlayedEntry[] {
  const player = createReplayPlayer(fixture)
  const startEdge = fixture.edges.find((edge) => edge.preCommandNodeId === player.currentNodeId())
  if (!startEdge) throw new Error('fixture has no edge playable from the start node')
  const outcome = player.runCommand(startEdge.commandId, startEdge.args)
  expect(outcome.matched).toBe(true)
  return serializeReplayHistory(player.played())
}

describe('serializeReplayHistory', () => {
  it('maps a played edge to a draft entry, preserving optional actionId', () => {
    const entries = serializeReplayHistory([
      {edgeId: 'e1', commandId: 'gen', targetNodeId: 'n1'},
      {edgeId: 'e2', commandId: 'reconcile', targetNodeId: 'n2', actionId: 'reconcile-amend'},
    ])
    expect(entries).toEqual([
      {edgeId: 'e1', commandId: 'gen', targetNodeId: 'n1'},
      {edgeId: 'e2', commandId: 'reconcile', targetNodeId: 'n2', actionId: 'reconcile-amend'},
    ])
  })
})

describe('restoreReplayThroughController', () => {
  it('replays a coherent history and pushes the resulting state through controller calls only', () => {
    const played = playedFromRealRun()
    expect(played.length).toBeGreaterThan(0)

    const expectedFiles = replayHistory(fixture, played).player.files()
    const sortedNames = Object.keys(expectedFiles).toSorted()

    const target = recordingTarget()
    const result = restoreReplayThroughController({
      target,
      fixture,
      played,
      defaults: {'greeting.napl': 'starter\n'},
      activeFile: 'greeting.napl',
    })

    expect(result.restored).toBe(true)
    expect(result.playedCount).toBe(played.length)

    const expectedCalls: ControllerCall[] = [
      ...sortedNames.map((name): ControllerCall => ['setFile', name, expectedFiles[name] ?? '']),
      ['setActiveFile', 'greeting.napl'],
    ]
    expect(target.calls).toEqual(expectedCalls)
  })

  it('only ever emits setFile and setActiveFile calls, never a url write', () => {
    const played = playedFromRealRun()
    const target = recordingTarget()
    restoreReplayThroughController({target, fixture, played, defaults: {}, activeFile: 'greeting.napl'})
    for (const call of target.calls) {
      expect(call[0] === 'setFile' || call[0] === 'setActiveFile').toBe(true)
    }
  })

  it('discards an incoherent history and resets files from defaults, without an active-file call', () => {
    const bogus: PlayedEntry[] = [{edgeId: 'not-a-real-edge', commandId: 'gen', targetNodeId: 'nowhere'}]
    const target = recordingTarget()
    const result = restoreReplayThroughController({
      target,
      fixture,
      played: bogus,
      defaults: {'a.napl': 'one\n', 'b.txt': 'two\n'},
      activeFile: 'a.napl',
    })

    expect(result.restored).toBe(false)
    expect(result.playedCount).toBe(0)
    expect(target.calls).toEqual([
      ['setFile', 'a.napl', 'one\n'],
      ['setFile', 'b.txt', 'two\n'],
    ])
  })

  it('discards a history whose edge lands on the wrong target node', () => {
    const played = playedFromRealRun()
    const tampered: PlayedEntry[] = played.map((entry, index) =>
      index === 0 ? {...entry, targetNodeId: 'tampered-node'} : entry,
    )
    const target = recordingTarget()
    const result = restoreReplayThroughController({
      target,
      fixture,
      played: tampered,
      defaults: {'greeting.napl': 'starter\n'},
    })
    expect(result.restored).toBe(false)
    expect(target.calls).toEqual([['setFile', 'greeting.napl', 'starter\n']])
  })
})
