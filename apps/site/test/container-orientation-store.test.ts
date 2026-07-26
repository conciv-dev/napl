// @vitest-environment jsdom
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest'
import {createContainerOrientationStore} from '../src/lib/container-orientation-store'

let resizeCallback: ResizeObserverCallback | null = null
let observerInstance: ResizeObserver | null = null
let disconnectCalls = 0

function createFakeResizeObserver(callback: ResizeObserverCallback): ResizeObserver {
  const instance: ResizeObserver = {
    observe(): void {},
    unobserve(): void {},
    disconnect(): void {
      disconnectCalls += 1
    },
  }
  resizeCallback = callback
  observerInstance = instance
  return instance
}

function triggerResize(): void {
  if (resizeCallback && observerInstance) resizeCallback([], observerInstance)
}

function makeElement(getWidth: () => number): HTMLElement {
  const element = document.createElement('div')
  vi.spyOn(element, 'getBoundingClientRect').mockImplementation(() => ({
    width: getWidth(),
    height: 0,
    top: 0,
    left: 0,
    right: 0,
    bottom: 0,
    x: 0,
    y: 0,
    toJSON: () => ({}),
  }))
  return element
}

beforeEach(() => {
  resizeCallback = null
  disconnectCalls = 0
  vi.stubGlobal('ResizeObserver', createFakeResizeObserver)
})

afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

describe('container orientation store', () => {
  it('reports horizontal for a wide host and vertical for a narrow one on attach', () => {
    const wide = createContainerOrientationStore(720)
    wide.attach(makeElement(() => 900))
    expect(wide.getSnapshot()).toBe(true)

    const narrow = createContainerOrientationStore(720)
    narrow.attach(makeElement(() => 400))
    expect(narrow.getSnapshot()).toBe(false)
  })

  it('emits only when the width crosses the breakpoint', () => {
    let width = 900
    const store = createContainerOrientationStore(720)
    store.attach(makeElement(() => width))

    const listener = vi.fn()
    store.subscribe(listener)
    expect(store.getSnapshot()).toBe(true)

    width = 800
    triggerResize()
    expect(listener).not.toHaveBeenCalled()
    expect(store.getSnapshot()).toBe(true)

    width = 500
    triggerResize()
    expect(listener).toHaveBeenCalledTimes(1)
    expect(store.getSnapshot()).toBe(false)

    width = 300
    triggerResize()
    expect(listener).toHaveBeenCalledTimes(1)
    expect(store.getSnapshot()).toBe(false)
  })

  it('disconnects its observer when the last subscriber leaves', () => {
    const store = createContainerOrientationStore(720)
    store.attach(makeElement(() => 900))
    const unsubscribe = store.subscribe(() => {})

    const before = disconnectCalls
    unsubscribe()
    expect(disconnectCalls).toBe(before + 1)
  })

  it('serves a horizontal server snapshot before any measurement', () => {
    const store = createContainerOrientationStore(720)
    expect(store.getServerSnapshot()).toBe(true)
  })
})
