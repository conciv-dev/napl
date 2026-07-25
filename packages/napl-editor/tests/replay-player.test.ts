import {describe, expect, it} from 'vitest'
import {createReplayPlayer} from '../src/index.ts'
import {buildSyntheticFixture, edgeId, nid, PROMPT_FIXED, trees} from './synthetic-fixture.ts'

const TS = {target: 'typescript'} as const

describe('state-graph player', () => {
  it('starts at the recorded start node', () => {
    const player = createReplayPlayer(buildSyntheticFixture())
    expect(player.currentNodeId()).toBe(nid('start'))
    expect(player.played()).toEqual([])
  })

  it('matches a command by state and appends to the played log', () => {
    const player = createReplayPlayer(buildSyntheticFixture())
    const outcome = player.runCommand('gen', TS)
    expect(outcome.matched).toBe(true)
    if (outcome.matched) expect(outcome.edge.edgeId).toBe(edgeId('flagged'))
    expect(player.currentNodeId()).toBe(nid('flagged'))
    expect(player.played().map((edge) => edge.edgeId)).toEqual([edgeId('flagged')])
  })

  it('reaches the clean node only after the learner edits the prompt then re-runs', () => {
    const player = createReplayPlayer(buildSyntheticFixture())
    player.runCommand('gen', TS)
    player.mutate({'greeting.napl': PROMPT_FIXED})
    expect(player.currentNodeId()).toBe(nid('fixed'))
    const outcome = player.runCommand('gen', TS)
    expect(outcome.matched).toBe(true)
    expect(player.currentNodeId()).toBe(nid('clean'))
    expect(player.played().map((edge) => edge.edgeId)).toEqual([edgeId('flagged'), edgeId('clean')])
  })

  it('never plays a result for a state that did not produce it and names diverging files', () => {
    const player = createReplayPlayer(buildSyntheticFixture())
    player.mutate({'greeting.napl': 'a prompt the recording never saw\n'})
    const outcome = player.runCommand('gen', TS)
    expect(outcome.matched).toBe(false)
    if (!outcome.matched) {
      expect(outcome.notice.divergingFiles).toContain('greeting.napl')
      expect(outcome.notice.nearestNodeId).not.toBeNull()
    }
    expect(player.played()).toEqual([])
  })

  it('replays an error edge, leaving the tree unchanged but logging the play', () => {
    const player = createReplayPlayer(buildSyntheticFixture())
    player.mutate(trees.broken)
    expect(player.currentNodeId()).toBe(nid('broken'))
    const outcome = player.runCommand('gen', TS)
    expect(outcome.matched).toBe(true)
    if (outcome.matched) expect(outcome.result.class).toBe('error')
    expect(player.currentNodeId()).toBe(nid('broken'))
    expect(player.played().map((edge) => edge.edgeId)).toEqual([edgeId('err')])
  })

  it('replays a no-op reconcile edge that leaves the tree unchanged', () => {
    const player = createReplayPlayer(buildSyntheticFixture())
    player.mutate(trees.clean)
    const outcome = player.runCommand('reconcile', TS)
    expect(outcome.matched).toBe(true)
    if (outcome.matched) expect(outcome.result.class).toBe('noop')
    expect(player.currentNodeId()).toBe(nid('clean'))
  })

  it('deletes a file through a null patch, keeping missing distinct from empty', () => {
    const player = createReplayPlayer(buildSyntheticFixture())
    player.mutate({'greeting.napl': PROMPT_FIXED})
    player.runCommand('gen', TS)
    expect(player.currentNodeId()).toBe(nid('clean'))
    player.mutate({'src/greeting.ts': null})
    expect(Object.keys(player.files())).not.toContain('src/greeting.ts')
    expect(player.currentNodeId()).not.toBe(nid('clean'))
    player.mutate({'src/greeting.ts': ''})
    expect(player.files()['src/greeting.ts']).toBe('')
  })

  it('resets to the start node and clears the log', () => {
    const player = createReplayPlayer(buildSyntheticFixture())
    player.runCommand('gen', TS)
    player.reset()
    expect(player.currentNodeId()).toBe(nid('start'))
    expect(player.played()).toEqual([])
  })
})
