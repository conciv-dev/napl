import {useSyncExternalStore} from 'react'
import {useStable} from './use-stable'

export const PANES_BREAKPOINT = 720

export interface ContainerOrientationStore {
  attach: (node: Element | null) => void
  subscribe: (onChange: () => void) => () => void
  getSnapshot: () => boolean
  getServerSnapshot: () => boolean
}

export function createContainerOrientationStore(breakpoint: number): ContainerOrientationStore {
  let horizontal = true
  let element: Element | null = null
  let observer: ResizeObserver | null = null
  const listeners = new Set<() => void>()

  const measure = (): void => {
    if (!element) return
    const next = element.getBoundingClientRect().width >= breakpoint
    if (next === horizontal) return
    horizontal = next
    for (const listener of listeners) listener()
  }

  const detach = (): void => {
    observer?.disconnect()
    observer = null
    element = null
  }

  return {
    attach(node) {
      detach()
      element = node
      if (!node) return
      horizontal = node.getBoundingClientRect().width >= breakpoint
      if (typeof ResizeObserver === 'undefined') return
      observer = new ResizeObserver(measure)
      observer.observe(node)
    },
    subscribe(onChange) {
      listeners.add(onChange)
      measure()
      return () => {
        listeners.delete(onChange)
        if (listeners.size === 0) detach()
      }
    },
    getSnapshot: () => horizontal,
    getServerSnapshot: () => true,
  }
}

export interface ContainerOrientation {
  attach: (node: Element | null) => void
  horizontal: boolean
}

export function useContainerOrientation(breakpoint: number = PANES_BREAKPOINT): ContainerOrientation {
  const store = useStable(() => createContainerOrientationStore(breakpoint))
  const horizontal = useSyncExternalStore(store.subscribe, store.getSnapshot, store.getServerSnapshot)
  return {attach: store.attach, horizontal}
}
