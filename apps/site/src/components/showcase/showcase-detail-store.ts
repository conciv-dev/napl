import {createReplayEngine, type HighlightRange, type RecordedSession, type ReplaySnapshot} from '@napl-lang/editor'
import {createReplayEngineAdapter} from '@/lib/engine-store-adapter'
import type {SessionStoreSlice} from '@/lib/session-store'

export interface ShowcaseDetailUiState {
  fileIndex: number
  promptHighlight: HighlightRange[]
  genHighlight: HighlightRange[]
}

export interface ShowcaseDetailSnapshot extends ShowcaseDetailUiState {
  replay: ReplaySnapshot
}

export interface ShowcaseDetailStore extends SessionStoreSlice {
  subscribe: (onChange: () => void) => () => void
  getSnapshot: () => ShowcaseDetailSnapshot
  getServerSnapshot: () => ShowcaseDetailSnapshot
  setFileIndex: (index: number) => void
  setPromptHighlight: (ranges: HighlightRange[]) => void
  setGenHighlight: (ranges: HighlightRange[]) => void
  setHighlights: (prompt: HighlightRange[], gen: HighlightRange[]) => void
  play: () => Promise<void>
  pause: () => void
  playing: () => boolean
}

export function createShowcaseDetailStore(session: RecordedSession, initialFileIndex: number): ShowcaseDetailStore {
  const engine = createReplayEngine(session, {speed: 1.3})
  const adapter = createReplayEngineAdapter(engine)
  const listeners = new Set<() => void>()

  let ui: ShowcaseDetailUiState = {
    fileIndex: initialFileIndex,
    promptHighlight: [],
    genHighlight: [],
  }

  const build = (): ShowcaseDetailSnapshot => ({...ui, replay: adapter.getSnapshot()})
  let cached = build()

  const notify = (): void => {
    cached = build()
    for (const listener of listeners) listener()
  }

  const patch = (next: Partial<ShowcaseDetailUiState>): void => {
    ui = {...ui, ...next}
    notify()
  }

  const unsubscribeAdapter = adapter.subscribe(notify)

  return {
    subscribe(onChange) {
      listeners.add(onChange)
      return () => {
        listeners.delete(onChange)
      }
    },
    getSnapshot: () => cached,
    getServerSnapshot: () => cached,
    setFileIndex(index) {
      if (index === ui.fileIndex) return
      patch({fileIndex: index})
    },
    setPromptHighlight(ranges) {
      patch({promptHighlight: ranges})
    },
    setGenHighlight(ranges) {
      patch({genHighlight: ranges})
    },
    setHighlights(prompt, gen) {
      patch({promptHighlight: prompt, genHighlight: gen})
    },
    play() {
      return engine.play()
    },
    pause() {
      engine.pause()
    },
    playing: () => engine.playing(),
    dispose() {
      unsubscribeAdapter()
      adapter.dispose()
      engine.pause()
      listeners.clear()
    },
  }
}
