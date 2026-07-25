import {describe, expect, it} from 'vitest'
import {createReplayPlayer, runCheck, type CheckInput, type ReplayPlayer, type TutorialCheck} from '../src/index.ts'
import {
  attributions,
  buildSyntheticFixture,
  edgeId,
  nid,
  PROMPT_FIXED,
  PROMPT_FIXED_ALT,
  trees,
} from './synthetic-fixture.ts'

const TS = {target: 'typescript'} as const

const inputFrom = (player: ReplayPlayer, selection: CheckInput['selection'] = null): CheckInput => ({
  files: player.files(),
  diagnostics: [],
  frontmatter: null,
  mapl: [],
  lastRun: {engine: 'replay', completed: true},
  editedSinceSolve: true,
  replay: {startNodeId: player.startNodeId, currentNodeId: player.currentNodeId(), played: player.played()},
  selection,
  attributions,
})

const toClean = (player: ReplayPlayer): void => {
  player.runCommand('gen', TS)
  player.mutate({'greeting.napl': PROMPT_FIXED})
  player.runCommand('gen', TS)
}

describe('replay-node check', () => {
  const check: TutorialCheck = {
    kind: 'replay-node',
    id: 'clean',
    label: 'Workspace matches clean gen',
    nodeId: nid('clean'),
  }

  it('passes when the workspace matches the node and history reaches it', () => {
    const player = createReplayPlayer(buildSyntheticFixture())
    toClean(player)
    expect(runCheck(check, inputFrom(player)).pass).toBe(true)
  })

  it('invalidates live when the learner edits away from the node', () => {
    const player = createReplayPlayer(buildSyntheticFixture())
    toClean(player)
    player.mutate({'greeting.napl': `${PROMPT_FIXED}\nextra line\n`})
    expect(runCheck(check, inputFrom(player)).pass).toBe(false)
  })

  it('fails when the workspace matches by coincidence but history never reached it', () => {
    const player = createReplayPlayer(buildSyntheticFixture())
    player.mutate(trees.clean)
    expect(player.currentNodeId()).toBe(nid('clean'))
    expect(runCheck(check, inputFrom(player)).pass).toBe(false)
  })
})

describe('replay-sequence check', () => {
  const ordered: TutorialCheck = {
    kind: 'replay-sequence',
    id: 'seq',
    label: 'Flagged run then clean run',
    steps: [[edgeId('flagged')], [edgeId('clean'), edgeId('cleanAlt')]],
  }

  it('passes when both steps are played in order and the terminal node holds', () => {
    const player = createReplayPlayer(buildSyntheticFixture())
    toClean(player)
    expect(runCheck(ordered, inputFrom(player)).pass).toBe(true)
  })

  it('accepts any variant within a group', () => {
    const player = createReplayPlayer(buildSyntheticFixture())
    player.runCommand('gen', TS)
    player.mutate({'greeting.napl': PROMPT_FIXED_ALT})
    player.runCommand('gen', TS)
    expect(player.played().map((edge) => edge.edgeId)).toEqual([edgeId('flagged'), edgeId('cleanAlt')])
    expect(runCheck(ordered, inputFrom(player)).pass).toBe(true)
  })

  it('does not complete on a direct jump to the terminal state without the earlier step', () => {
    const player = createReplayPlayer(buildSyntheticFixture())
    player.mutate({'greeting.napl': PROMPT_FIXED})
    player.runCommand('gen', TS)
    expect(player.currentNodeId()).toBe(nid('clean'))
    expect(runCheck(ordered, inputFrom(player)).pass).toBe(false)
  })
})

describe('workflow-action check', () => {
  it('completes reconcile-amend when the reconcile edge is played and its node holds', () => {
    const player = createReplayPlayer(buildSyntheticFixture())
    player.mutate(trees.drift)
    player.runCommand('reconcile', TS)
    expect(player.currentNodeId()).toBe(nid('reconciled'))
    const check: TutorialCheck = {
      kind: 'workflow-action',
      id: 'amend',
      label: 'Reconcile amends',
      actionId: 'reconcile-amend',
    }
    expect(runCheck(check, inputFrom(player)).pass).toBe(true)
  })

  it('completes drift-discard through forced regeneration and invalidates when leaving the node', () => {
    const player = createReplayPlayer(buildSyntheticFixture())
    player.mutate(trees.drift)
    player.runCommand('gen-force', TS)
    expect(player.currentNodeId()).toBe(nid('clean'))
    const check: TutorialCheck = {
      kind: 'workflow-action',
      id: 'discard',
      label: 'Discard drift',
      actionId: 'drift-discard',
    }
    expect(runCheck(check, inputFrom(player)).pass).toBe(true)
    player.mutate({'greeting.napl': `${PROMPT_FIXED}\nmoved on\n`})
    expect(runCheck(check, inputFrom(player)).pass).toBe(false)
  })

  it('does not accept reconcile-amend for a forced-regeneration play', () => {
    const player = createReplayPlayer(buildSyntheticFixture())
    player.mutate(trees.drift)
    player.runCommand('gen-force', TS)
    const check: TutorialCheck = {
      kind: 'workflow-action',
      id: 'amend',
      label: 'Reconcile amends',
      actionId: 'reconcile-amend',
    }
    expect(runCheck(check, inputFrom(player)).pass).toBe(false)
  })

  it('does not accept reconcile-amend for a no-op reconcile that carries no recorded actionId', () => {
    const player = createReplayPlayer(buildSyntheticFixture())
    player.mutate(trees.clean)
    player.runCommand('reconcile', TS)
    expect(player.currentNodeId()).toBe(nid('clean'))
    expect(player.played().every((edge) => edge.actionId === undefined)).toBe(true)
    const check: TutorialCheck = {
      kind: 'workflow-action',
      id: 'amend',
      label: 'Reconcile amends',
      actionId: 'reconcile-amend',
    }
    expect(runCheck(check, inputFrom(player)).pass).toBe(false)
  })
})

describe('attribution-selected check', () => {
  const check: TutorialCheck = {
    kind: 'attribution-selected',
    id: 'attr',
    label: 'Selected the sentence that produced the line',
    generatedRangeId: 'range-3',
    promptSentenceId: 'sentence-2',
    genId: 'gen-1',
  }
  const selection = {generatedRangeId: 'range-3', promptSentenceId: 'sentence-2', genId: 'gen-1'}

  const atClean = (): ReplayPlayer => {
    const player = createReplayPlayer(buildSyntheticFixture())
    toClean(player)
    expect(player.currentNodeId()).toBe(nid('clean'))
    return player
  }

  it('passes only when the selection resolves against a live attribution record in the current node', () => {
    expect(runCheck(check, inputFrom(atClean(), selection)).pass).toBe(true)
  })

  it('fails when the selection is cleared or points elsewhere', () => {
    const player = atClean()
    expect(runCheck(check, inputFrom(player, null)).pass).toBe(false)
    const wrong = inputFrom(player, {generatedRangeId: 'range-9', promptSentenceId: 'sentence-2', genId: 'gen-1'})
    expect(runCheck(check, wrong).pass).toBe(false)
  })

  it('fails when the selection no longer resolves because the workspace moved off the generation node', () => {
    const player = createReplayPlayer(buildSyntheticFixture())
    player.runCommand('gen', TS)
    expect(player.currentNodeId()).toBe(nid('flagged'))
    expect(runCheck(check, inputFrom(player, selection)).pass).toBe(false)
  })
})
