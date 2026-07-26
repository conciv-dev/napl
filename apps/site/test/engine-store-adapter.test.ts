// @vitest-environment jsdom
import {createElement} from 'react'
import {useSyncExternalStore} from 'react'
import {afterEach, describe, expect, it, vi} from 'vitest'
import {act, cleanup, render} from '@testing-library/react'
import {createReplayEngine, type RecordedSession, type ReplayEngine} from '@napl-lang/editor'
import {createReplayEngineAdapter} from '../src/lib/engine-store-adapter'
import {createSessionStore} from '../src/lib/session-store'

const session: RecordedSession = {
  task: 'demo',
  files: {'a.txt': 'x'},
  events: [
    {type: 'task', task: 'demo'},
    {type: 'file-edit', path: 'a.txt', content: 'y'},
  ],
}

function freshEngine(): ReplayEngine {
  return createReplayEngine(session, {instant: true})
}

afterEach(() => {
  cleanup()
})

describe('replay engine store adapter', () => {
  it('returns a stable snapshot reference until a mutation lands', () => {
    const engine = freshEngine()
    const adapter = createReplayEngineAdapter(engine)

    const first = adapter.getSnapshot()
    expect(adapter.getSnapshot()).toBe(first)
    expect(adapter.getSnapshot()).toBe(first)

    act(() => {
      engine.seek(1)
    })

    const second = adapter.getSnapshot()
    expect(second).not.toBe(first)
    expect(second.position).toBe(1)
    expect(adapter.getSnapshot()).toBe(second)
  })

  it('notifies subscribers on mutation and stops after unsubscribe', () => {
    const engine = freshEngine()
    const adapter = createReplayEngineAdapter(engine)
    const listener = vi.fn()

    const unsubscribe = adapter.subscribe(listener)
    engine.seek(1)
    expect(listener).toHaveBeenCalledTimes(1)

    unsubscribe()
    engine.seek(2)
    expect(listener).toHaveBeenCalledTimes(1)
  })

  it('does not re-render an adapter-backed component when getSnapshot is read without a mutation', () => {
    const engine = freshEngine()
    const adapter = createReplayEngineAdapter(engine)
    let renders = 0

    function Probe(): null {
      renders += 1
      useSyncExternalStore(adapter.subscribe, adapter.getSnapshot, adapter.getServerSnapshot)
      return null
    }

    render(createElement(Probe))
    expect(renders).toBe(1)

    adapter.getSnapshot()
    adapter.getSnapshot()
    expect(renders).toBe(1)

    act(() => {
      engine.seek(1)
    })
    expect(renders).toBe(2)
  })

  it('exposes a deterministic initial server snapshot', () => {
    const engine = freshEngine()
    const adapter = createReplayEngineAdapter(engine)
    const initial = adapter.getServerSnapshot()
    expect(initial.position).toBe(0)

    act(() => {
      engine.seek(1)
    })
    expect(adapter.getServerSnapshot()).toBe(initial)
  })

  it('disposes through the session store releaseOwner, detaching from the engine', () => {
    const engine = freshEngine()
    const adapter = createReplayEngineAdapter(engine)
    const store = createSessionStore()
    store.registerSlice('owner-a', adapter)

    const listener = vi.fn()
    adapter.subscribe(listener)

    store.releaseOwner('owner-a')

    engine.seek(1)
    expect(listener).not.toHaveBeenCalled()
  })
})
