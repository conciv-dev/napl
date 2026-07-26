import {createReplayEngine, type HighlightRange, type RecordedSession, type ReplaySnapshot} from '@napl-lang/editor'
import {createReplayEngineAdapter} from '@/lib/engine-store-adapter'
import type {SessionStoreSlice} from '@/lib/session-store'

export interface PlaygroundUiState {
  prompt: string
  activeLangFile: string
  activeGenFile: string
  promptHighlight: HighlightRange[]
  genHighlight: Record<string, HighlightRange[]>
}

export interface PlaygroundSnapshot extends PlaygroundUiState {
  replay: ReplaySnapshot
}

export interface PlaygroundStoreConfig {
  prompt: string
  activeLangFile: string
  defaultLangFile: string
  defaultGenFile: string
  speed: number
}

export interface PlaygroundStore extends SessionStoreSlice {
  readonly length: number
  subscribe: (onChange: () => void) => () => void
  getSnapshot: () => PlaygroundSnapshot
  getServerSnapshot: () => PlaygroundSnapshot
  getState: () => PlaygroundUiState
  setPrompt: (next: string) => void
  setActiveLangFile: (name: string) => void
  setActiveGenFile: (name: string) => void
  setHighlights: (prompt: HighlightRange[], gen: Record<string, HighlightRange[]>) => void
  play: () => Promise<void>
  pause: () => void
  seek: (position: number) => void
  reset: () => void
}

export function createPlaygroundStore(session: RecordedSession, config: PlaygroundStoreConfig): PlaygroundStore {
  const engine = createReplayEngine(session, {speed: config.speed})
  const adapter = createReplayEngineAdapter(engine)
  const listeners = new Set<() => void>()

  let ui: PlaygroundUiState = {
    prompt: config.prompt,
    activeLangFile: config.activeLangFile,
    activeGenFile: config.defaultGenFile,
    promptHighlight: [],
    genHighlight: {},
  }

  const build = (): PlaygroundSnapshot => ({...ui, replay: adapter.getSnapshot()})
  let cached = build()

  const notify = (): void => {
    cached = build()
    for (const listener of listeners) listener()
  }

  const patch = (next: Partial<PlaygroundUiState>): void => {
    ui = {...ui, ...next}
    notify()
  }

  const unsubscribeAdapter = adapter.subscribe(notify)

  return {
    length: engine.length,
    subscribe(onChange) {
      listeners.add(onChange)
      return () => {
        listeners.delete(onChange)
        if (listeners.size === 0) engine.pause()
      }
    },
    getSnapshot: () => cached,
    getServerSnapshot: () => cached,
    getState: () => ui,
    setPrompt(next) {
      if (next === ui.prompt) return
      patch({prompt: next})
    },
    setActiveLangFile(name) {
      if (name === ui.activeLangFile) return
      patch({activeLangFile: name})
    },
    setActiveGenFile(name) {
      if (name === ui.activeGenFile) return
      patch({activeGenFile: name})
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
    seek(position) {
      engine.pause()
      engine.seek(position)
    },
    reset() {
      engine.pause()
      engine.reset()
      patch({activeLangFile: config.defaultLangFile, activeGenFile: config.defaultGenFile})
    },
    dispose() {
      unsubscribeAdapter()
      adapter.dispose()
      engine.pause()
      listeners.clear()
    },
  }
}
