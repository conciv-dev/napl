import {
  createReplayPlayer,
  type AttributionSelection,
  type CommandArgs,
  type CommandOutcome,
  type HighlightRange,
  type ReplayCommandId,
  type ReplayFixture,
  type ReplayPlayerState,
} from '@napl-lang/editor'
import {createStore, type StoreApi} from 'zustand/vanilla'
import type {ReplaySelectionRegion} from '@/lib/replay-selection'
import {selectionForRegion} from '@/lib/replay-selection'
import {replayHistory} from '@/lib/replay-restore'
import type {PlayedEntry} from '@/lib/state-codecs/draft-codec'

export interface HighlightTarget {
  file: string
  ranges: HighlightRange[]
}

export interface ReplayPlaygroundState {
  outcome: CommandOutcome | null
  generated: string[]
  selection: AttributionSelection | null
  highlight: HighlightTarget | null
  activeFile: string
  player: ReplayPlayerState
}

export interface ReplayPlaygroundStore extends StoreApi<ReplayPlaygroundState> {
  runCommand: (commandId: ReplayCommandId, args: CommandArgs) => void
  mutateFile: (name: string, content: string) => void
  deleteFile: (name: string) => void
  reset: () => void
  setActiveFile: (name: string) => void
  applySelection: (region: ReplaySelectionRegion, focus: 'prompt' | 'generated', promptFile: string) => void
  clearSelection: () => void
}

export const isPromptName = (name: string): boolean => name.endsWith('.napl') || name.endsWith('.\u{1F9D1}')

const changedPaths = (before: Record<string, string>, after: Record<string, string>): string[] => {
  const paths = new Set([...Object.keys(before), ...Object.keys(after)])
  const changed: string[] = []
  for (const path of paths) {
    if (before[path] !== after[path]) changed.push(path)
  }
  return changed.toSorted()
}

const defaultActiveFile = (files: Record<string, string>): string => {
  const names = Object.keys(files)
  return names.find(isPromptName) ?? names[0] ?? ''
}

const seedPlayer = (fixture: ReplayFixture, played: readonly PlayedEntry[]): ReturnType<typeof createReplayPlayer> => {
  if (played.length === 0) return createReplayPlayer(fixture)
  const restored = replayHistory(fixture, played)
  return restored.ok ? restored.player : createReplayPlayer(fixture)
}

export function createReplayPlaygroundStore(
  fixture: ReplayFixture,
  initialPlayed: readonly PlayedEntry[] = [],
): ReplayPlaygroundStore {
  const player = seedPlayer(fixture, initialPlayed)
  const store = createStore<ReplayPlaygroundState>(() => ({
    outcome: null,
    generated: [],
    selection: null,
    highlight: null,
    activeFile: defaultActiveFile(player.files()),
    player: player.snapshot(),
  }))
  const {getState, setState} = store

  return Object.assign(store, {
    runCommand(commandId: ReplayCommandId, args: CommandArgs) {
      const before = player.files()
      const outcome = player.runCommand(commandId, args)
      setState({
        outcome,
        generated: outcome.matched ? changedPaths(before, player.files()) : [],
        selection: null,
        highlight: null,
        player: player.snapshot(),
      })
    },
    mutateFile(name: string, content: string) {
      player.mutate({[name]: content})
      setState({selection: null, highlight: null, player: player.snapshot()})
    },
    deleteFile(name: string) {
      player.mutate({[name]: null})
      setState({outcome: null, generated: [], selection: null, highlight: null, player: player.snapshot()})
    },
    reset() {
      player.reset()
      setState({
        outcome: null,
        generated: [],
        selection: null,
        highlight: null,
        activeFile: defaultActiveFile(player.files()),
        player: player.snapshot(),
      })
    },
    setActiveFile(name: string) {
      if (name === getState().activeFile) return
      setState({activeFile: name})
    },
    applySelection(region: ReplaySelectionRegion, focus: 'prompt' | 'generated', promptFile: string) {
      const selection = selectionForRegion(region)
      if (focus === 'prompt') {
        setState({selection, activeFile: promptFile, highlight: {file: promptFile, ranges: [region.promptLines]}})
      } else {
        setState({selection, activeFile: region.file, highlight: {file: region.file, ranges: [region.genLines]}})
      }
    },
    clearSelection() {
      setState({selection: null, highlight: null})
    },
  })
}
