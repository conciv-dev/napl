// @vitest-environment jsdom
import {createElement} from 'react'
import {afterEach, describe, expect, it, vi} from 'vitest'
import {act, cleanup, render} from '@testing-library/react'
import {useStore} from 'zustand'
import type {RecordedSession, ReplaySnapshot} from '@napl-lang/editor'
import {createPlaygroundStore, type PlaygroundStore} from '../src/components/playground/playground-store'
import {createShowcaseDetailStore} from '../src/components/showcase/showcase-detail-store'

const session: RecordedSession = {
  task: 'demo',
  files: {'a.txt': 'x'},
  events: [
    {type: 'task', task: 'demo'},
    {type: 'file-edit', path: 'a.txt', content: 'y'},
  ],
}

function freshStore(): PlaygroundStore {
  return createPlaygroundStore(session, {
    prompt: 'p',
    activeLangFile: 'a.txt',
    defaultLangFile: 'a.txt',
    defaultGenFile: 'a.txt',
    speed: 1,
  })
}

afterEach(() => {
  cleanup()
})

describe('playground store engine lifecycle', () => {
  it('exposes a deterministic initial replay snapshot and keeps it frozen until the first subscriber attaches', () => {
    const store = freshStore()
    const initial = store.getState().replay
    expect(initial.position).toBe(0)
    expect(store.getState().replay).toBe(initial)

    store.seek(1)
    expect(store.getState().replay).toBe(initial)
    expect(store.getState().replay.position).toBe(0)
  })

  it('attaches the engine on the first subscriber and flows engine snapshots into state.replay', () => {
    const store = freshStore()
    const before = store.getState().replay

    const unsubscribe = store.subscribe(() => {})
    store.seek(1)

    const after = store.getState().replay
    expect(after).not.toBe(before)
    expect(after.position).toBe(1)

    unsubscribe()
  })

  it('keeps a stable state.replay reference between engine ticks', () => {
    const store = freshStore()
    const unsubscribe = store.subscribe(() => {})

    const first = store.getState().replay
    expect(store.getState().replay).toBe(first)
    expect(store.getState().replay).toBe(first)

    store.seek(1)

    const second = store.getState().replay
    expect(second).not.toBe(first)
    expect(second.position).toBe(1)
    expect(store.getState().replay).toBe(second)

    unsubscribe()
  })

  it('notifies subscribers on an engine tick and stops after the last unsubscribe detaches the engine', () => {
    const store = freshStore()
    const listener = vi.fn()

    const unsubscribe = store.subscribe(listener)
    store.seek(1)
    expect(listener).toHaveBeenCalled()

    const frozen = store.getState().replay
    expect(frozen.position).toBe(1)
    const callsBefore = listener.mock.calls.length

    unsubscribe()
    store.seek(2)

    expect(listener.mock.calls.length).toBe(callsBefore)
    expect(store.getState().replay).toBe(frozen)
    expect(store.getState().replay.position).toBe(1)
  })

  it('ref-counts the engine bridge, detaching only when the final subscriber leaves', () => {
    const store = freshStore()
    const first = vi.fn()
    const second = vi.fn()

    const unsubscribeFirst = store.subscribe(first)
    const unsubscribeSecond = store.subscribe(second)

    unsubscribeFirst()
    store.seek(1)
    expect(second).toHaveBeenCalled()
    expect(store.getState().replay.position).toBe(1)

    const frozen = store.getState().replay
    unsubscribeSecond()
    store.seek(2)
    expect(store.getState().replay).toBe(frozen)
    expect(store.getState().replay.position).toBe(1)
  })

  it('re-renders a store-backed component on an engine tick but not on plain reads', () => {
    const store = freshStore()
    let renders = 0

    function Probe(): null {
      renders += 1
      useStore(store, (state) => state.replay)
      return null
    }

    render(createElement(Probe))
    const mounted = renders
    expect(mounted).toBeGreaterThan(0)

    const read = store.getState().replay
    expect(store.getState().replay).toBe(read)
    expect(store.getState().replay).toBe(read)
    expect(renders).toBe(mounted)

    act(() => {
      store.seek(1)
    })
    expect(renders).toBeGreaterThan(mounted)
  })

  it('re-attaches the engine on a fresh subscriber after full detachment and catches state up', () => {
    const store = freshStore()

    const firstPass = store.subscribe(() => {})
    store.seek(1)
    firstPass()

    store.seek(2)
    expect(store.getState().replay.position).toBe(1)

    const listener = vi.fn()
    const secondPass = store.subscribe(listener)
    expect(store.getState().replay.position).toBe(2)

    store.seek(1)
    expect(store.getState().replay.position).toBe(1)
    expect(listener).toHaveBeenCalled()

    secondPass()
  })

  it('treats a repeated unsubscribe of the same subscriber as a no-op that never detaches a remaining subscriber', () => {
    const store = freshStore()
    const remaining = vi.fn()

    const unsubscribeOnce = store.subscribe(() => {})
    const unsubscribeRemaining = store.subscribe(remaining)

    unsubscribeOnce()
    unsubscribeOnce()

    store.seek(1)
    expect(remaining).toHaveBeenCalled()
    expect(store.getState().replay.position).toBe(1)

    unsubscribeRemaining()
    const frozen = store.getState().replay
    store.seek(2)
    expect(store.getState().replay).toBe(frozen)
    expect(store.getState().replay.position).toBe(1)
  })

  it('survives a subscribe-and-unsubscribe issued from inside a listener during an engine notification', () => {
    const store = freshStore()
    let reentered = false

    const outer = store.subscribe(() => {
      if (reentered) return
      reentered = true
      const inner = store.subscribe(() => {})
      inner()
    })

    expect(() => store.seek(1)).not.toThrow()
    expect(reentered).toBe(true)

    const listener = vi.fn()
    const check = store.subscribe(listener)
    store.seek(2)
    expect(listener).toHaveBeenCalled()
    expect(store.getState().replay.position).toBe(2)

    outer()
    check()
    const frozen = store.getState().replay
    store.seek(0)
    expect(store.getState().replay).toBe(frozen)
    expect(store.getState().replay.position).toBe(2)
  })

  it('keeps getInitialState pinned to the deterministic initial snapshot after an attached engine mutation advances state', () => {
    const store = freshStore()
    const initial = store.getInitialState().replay
    expect(initial.position).toBe(0)

    const unsubscribe = store.subscribe(() => {})
    store.seek(1)
    expect(store.getState().replay.position).toBe(1)

    expect(store.getInitialState().replay).toBe(initial)
    expect(store.getInitialState().replay.position).toBe(0)

    unsubscribe()
  })
})

interface BridgeStore {
  getState(): {replay: ReplaySnapshot}
  subscribe(listener: () => void): () => void
}

function runBridgeCoreSuite<Store extends BridgeStore>(makeStore: () => Store, tick: (store: Store) => void): void {
  it('attaches the engine on the first subscriber and flows snapshots into state.replay', () => {
    const store = makeStore()
    const listener = vi.fn()
    const unsubscribe = store.subscribe(listener)

    const before = store.getState().replay
    tick(store)

    expect(listener).toHaveBeenCalled()
    expect(store.getState().replay).not.toBe(before)

    unsubscribe()
  })

  it('detaches the engine on the last unsubscribe so further ticks neither notify nor flow', () => {
    const store = makeStore()
    const listener = vi.fn()

    const unsubscribe = store.subscribe(listener)
    tick(store)
    const frozen = store.getState().replay
    const calls = listener.mock.calls.length

    unsubscribe()
    tick(store)

    expect(listener.mock.calls.length).toBe(calls)
    expect(store.getState().replay).toBe(frozen)
  })

  it('ref-counts the engine bridge, detaching only when the final subscriber leaves', () => {
    const store = makeStore()
    const first = vi.fn()
    const second = vi.fn()

    const unsubscribeFirst = store.subscribe(first)
    const unsubscribeSecond = store.subscribe(second)

    unsubscribeFirst()
    tick(store)
    expect(second).toHaveBeenCalled()

    const frozen = store.getState().replay
    unsubscribeSecond()
    tick(store)
    expect(store.getState().replay).toBe(frozen)
  })
}

describe('showcase detail store engine lifecycle', () => {
  runBridgeCoreSuite(
    () => createShowcaseDetailStore(session, 0),
    (store) => store.pause(),
  )
})
