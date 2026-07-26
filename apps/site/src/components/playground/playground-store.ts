import {createReplayEngine, type HighlightRange, type RecordedSession, type ReplaySnapshot} from '@napl-lang/editor'
import {createStore, type StoreApi} from 'zustand/vanilla'

export interface PlaygroundState {
  prompt: string
  activeLangFile: string
  activeGenFile: string
  promptHighlight: HighlightRange[]
  genHighlight: Record<string, HighlightRange[]>
  replay: ReplaySnapshot
}

export interface PlaygroundStoreConfig {
  prompt: string
  activeLangFile: string
  defaultLangFile: string
  defaultGenFile: string
  speed: number
}

export interface PlaygroundStore extends StoreApi<PlaygroundState> {
  readonly length: number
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
  const store = createStore<PlaygroundState>(() => ({
    prompt: config.prompt,
    activeLangFile: config.activeLangFile,
    activeGenFile: config.defaultGenFile,
    promptHighlight: [],
    genHighlight: {},
    replay: engine.snapshot(),
  }))
  const {getState, setState} = store
  const baseSubscribe = store.subscribe.bind(store)

  let subscriberCount = 0
  let detachEngine: (() => void) | null = null

  store.subscribe = ((listener: Parameters<typeof baseSubscribe>[0]) => {
    if (subscriberCount === 0) {
      const unsubscribeEngine = engine.subscribe((snapshot) => setState({replay: snapshot}))
      detachEngine = () => {
        unsubscribeEngine()
        engine.pause()
      }
    }
    subscriberCount += 1
    const off = baseSubscribe(listener)
    let active = true
    return () => {
      if (!active) return
      active = false
      off()
      subscriberCount -= 1
      if (subscriberCount === 0 && detachEngine) {
        detachEngine()
        detachEngine = null
      }
    }
  }) as typeof store.subscribe

  return Object.assign(store, {
    length: engine.length,
    setPrompt(next: string) {
      if (next === getState().prompt) return
      setState({prompt: next})
    },
    setActiveLangFile(name: string) {
      if (name === getState().activeLangFile) return
      setState({activeLangFile: name})
    },
    setActiveGenFile(name: string) {
      if (name === getState().activeGenFile) return
      setState({activeGenFile: name})
    },
    setHighlights(prompt: HighlightRange[], gen: Record<string, HighlightRange[]>) {
      setState({promptHighlight: prompt, genHighlight: gen})
    },
    play() {
      return engine.play()
    },
    pause() {
      engine.pause()
    },
    seek(position: number) {
      engine.pause()
      engine.seek(position)
    },
    reset() {
      engine.pause()
      engine.reset()
      setState({activeLangFile: config.defaultLangFile, activeGenFile: config.defaultGenFile})
    },
  })
}
