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
import type {SessionStoreSlice} from '@/lib/session-store'
import type {ReplaySelectionRegion} from '@/lib/replay-selection'
import {selectionForRegion} from '@/lib/replay-selection'
import {replayHistory} from '@/lib/replay-restore'
import type {PlayedEntry} from '@/lib/state-codecs/draft-codec'

export interface HighlightTarget {
  file: string
  ranges: HighlightRange[]
}

export interface ReplayPlaygroundUiState {
  outcome: CommandOutcome | null
  generated: string[]
  selection: AttributionSelection | null
  highlight: HighlightTarget | null
  activeFile: string
}

export interface ReplayPlaygroundSnapshot extends ReplayPlaygroundUiState {
  player: ReplayPlayerState
}

export interface ReplayPlaygroundStore extends SessionStoreSlice {
  subscribe: (onChange: () => void) => () => void
  getSnapshot: () => ReplayPlaygroundSnapshot
  getServerSnapshot: () => ReplayPlaygroundSnapshot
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
  const listeners = new Set<() => void>()

  let ui: ReplayPlaygroundUiState = {
    outcome: null,
    generated: [],
    selection: null,
    highlight: null,
    activeFile: defaultActiveFile(player.files()),
  }

  const build = (): ReplayPlaygroundSnapshot => ({...ui, player: player.snapshot()})
  let cached = build()

  const notify = (): void => {
    cached = build()
    for (const listener of listeners) listener()
  }

  const clearSelectionState = (): void => {
    ui = {...ui, selection: null, highlight: null}
  }

  return {
    subscribe(onChange) {
      listeners.add(onChange)
      return () => {
        listeners.delete(onChange)
      }
    },
    getSnapshot: () => cached,
    getServerSnapshot: () => cached,
    runCommand(commandId, args) {
      const before = player.files()
      const outcome = player.runCommand(commandId, args)
      clearSelectionState()
      ui = {...ui, outcome, generated: outcome.matched ? changedPaths(before, player.files()) : []}
      notify()
    },
    mutateFile(name, content) {
      player.mutate({[name]: content})
      clearSelectionState()
      notify()
    },
    deleteFile(name) {
      player.mutate({[name]: null})
      clearSelectionState()
      ui = {...ui, outcome: null, generated: []}
      notify()
    },
    reset() {
      player.reset()
      clearSelectionState()
      ui = {...ui, outcome: null, generated: [], activeFile: defaultActiveFile(player.files())}
      notify()
    },
    setActiveFile(name) {
      if (name === ui.activeFile) return
      ui = {...ui, activeFile: name}
      notify()
    },
    applySelection(region, focus, promptFile) {
      const selection = selectionForRegion(region)
      if (focus === 'prompt') {
        ui = {...ui, selection, activeFile: promptFile, highlight: {file: promptFile, ranges: [region.promptLines]}}
      } else {
        ui = {...ui, selection, activeFile: region.file, highlight: {file: region.file, ranges: [region.genLines]}}
      }
      notify()
    },
    clearSelection() {
      clearSelectionState()
      notify()
    },
    dispose() {
      listeners.clear()
    },
  }
}
