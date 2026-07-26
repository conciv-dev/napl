import type {ReplayEngine, ReplaySnapshot} from '@napl-lang/editor'
import type {SessionStoreSlice} from './session-store'

export interface EngineStoreAdapter<TSnapshot> extends SessionStoreSlice {
  subscribe: (onChange: () => void) => () => void
  getSnapshot: () => TSnapshot
  getServerSnapshot: () => TSnapshot
}

export function createReplayEngineAdapter(engine: ReplayEngine): EngineStoreAdapter<ReplaySnapshot> {
  const initial = engine.snapshot()
  let cached = initial
  const listeners = new Set<() => void>()

  const unsubscribeEngine = engine.subscribe((snapshot) => {
    cached = snapshot
    for (const listener of listeners) listener()
  })

  return {
    subscribe(onChange) {
      listeners.add(onChange)
      return () => {
        listeners.delete(onChange)
      }
    },
    getSnapshot: () => cached,
    getServerSnapshot: () => initial,
    dispose() {
      unsubscribeEngine()
      listeners.clear()
    },
  }
}
