import {createReplayPlayer, type PlayedEdge, type ReplayFixture, type ReplayPlayer} from '@napl-lang/editor'
import type {PlayedEntry} from '@/lib/state-codecs/draft-codec'

export interface ReplayRestoreTarget {
  setFile(name: string, content: string): void
  setActiveFile(name: string): void
}

export interface ReplayRestoreInput {
  readonly target: ReplayRestoreTarget
  readonly fixture: ReplayFixture
  readonly played: readonly PlayedEntry[]
  readonly defaults: Readonly<Record<string, string>>
  readonly activeFile?: string
}

export interface ReplayRestoreResult {
  readonly restored: boolean
  readonly playedCount: number
}

export function serializeReplayHistory(played: readonly PlayedEdge[]): PlayedEntry[] {
  return played.map((edge) => {
    const entry: PlayedEntry = {edgeId: edge.edgeId, commandId: edge.commandId, targetNodeId: edge.targetNodeId}
    if (edge.actionId !== undefined) entry.actionId = edge.actionId
    return entry
  })
}

export interface ReplayHistoryResult {
  readonly ok: boolean
  readonly player: ReplayPlayer
}

export function replayHistory(fixture: ReplayFixture, played: readonly PlayedEntry[]): ReplayHistoryResult {
  const edgeById = new Map(fixture.edges.map((edge) => [edge.edgeId, edge]))
  const player = createReplayPlayer(fixture)
  for (const entry of played) {
    const edge = edgeById.get(entry.edgeId)
    if (!edge) {
      player.reset()
      return {ok: false, player}
    }
    const outcome = player.runCommand(edge.commandId, edge.args)
    if (!outcome.matched || outcome.targetNodeId !== entry.targetNodeId) {
      player.reset()
      return {ok: false, player}
    }
  }
  return {ok: true, player}
}

export function restoreReplayThroughController(input: ReplayRestoreInput): ReplayRestoreResult {
  const {ok, player} = replayHistory(input.fixture, input.played)
  if (!ok) {
    for (const name of Object.keys(input.defaults).toSorted()) {
      input.target.setFile(name, input.defaults[name] ?? '')
    }
    return {restored: false, playedCount: 0}
  }
  const files = player.files()
  for (const name of Object.keys(files).toSorted()) {
    input.target.setFile(name, files[name] ?? '')
  }
  if (input.activeFile !== undefined) input.target.setActiveFile(input.activeFile)
  return {restored: true, playedCount: input.played.length}
}
