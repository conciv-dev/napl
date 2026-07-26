import {createReplayEngine, type HighlightRange, type RecordedSession, type ReplaySnapshot} from '@napl-lang/editor'
import {createStore, type StoreApi} from 'zustand/vanilla'

export interface ShowcaseDetailState {
  fileIndex: number
  promptHighlight: HighlightRange[]
  genHighlight: HighlightRange[]
  replay: ReplaySnapshot
}

export interface ShowcaseDetailStore extends StoreApi<ShowcaseDetailState> {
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
  const store = createStore<ShowcaseDetailState>(() => ({
    fileIndex: initialFileIndex,
    promptHighlight: [],
    genHighlight: [],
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
    setFileIndex(index: number) {
      if (index === getState().fileIndex) return
      setState({fileIndex: index})
    },
    setPromptHighlight(ranges: HighlightRange[]) {
      setState({promptHighlight: ranges})
    },
    setGenHighlight(ranges: HighlightRange[]) {
      setState({genHighlight: ranges})
    },
    setHighlights(prompt: HighlightRange[], gen: HighlightRange[]) {
      setState({promptHighlight: prompt, genHighlight: gen})
    },
    play() {
      return engine.play()
    },
    pause() {
      engine.pause()
    },
    playing: () => engine.playing(),
  })
}
