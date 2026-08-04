import {useSyncExternalStore, type ReactElement, type ReactNode} from 'react'
import {useStable} from './use-stable'

interface VisibilityStore {
  attach: (node: Element | null) => void
  subscribe: (onChange: () => void) => () => void
  getSnapshot: () => boolean
  getServerSnapshot: () => boolean
}

const isIntersecting = (entry: IntersectionObserverEntry): boolean => entry.isIntersecting

function createVisibilityStore(rootMargin: string, onAttach: (() => void) | undefined): VisibilityStore {
  let visible = false
  let attached = false
  let observer: IntersectionObserver | null = null
  const listeners = new Set<() => void>()

  const notify = (): void => {
    for (const listener of listeners) listener()
  }

  const stopObserving = (): void => {
    observer?.disconnect()
    observer = null
  }

  const reveal = (): void => {
    if (visible) return
    visible = true
    stopObserving()
    notify()
  }

  const startObserving = (node: Element): void => {
    if (typeof IntersectionObserver === 'undefined') {
      reveal()
      return
    }
    observer = new IntersectionObserver(
      (entries) => {
        if (entries.some(isIntersecting)) reveal()
      },
      {rootMargin},
    )
    observer.observe(node)
  }

  const announceAttach = (): void => {
    if (attached) return
    attached = true
    onAttach?.()
  }

  return {
    attach(node) {
      if (node) announceAttach()
      if (visible) return
      stopObserving()
      if (!node) return
      startObserving(node)
    },
    subscribe(onChange) {
      listeners.add(onChange)
      return () => {
        listeners.delete(onChange)
        if (listeners.size === 0) stopObserving()
      }
    },
    getSnapshot: () => visible,
    getServerSnapshot: () => false,
  }
}

export interface LazyMountProps {
  children: ReactNode
  fallback: ReactNode
  rootMargin?: string
  className?: string
  dataAttributes?: Record<string, string>
  onAttach?: () => void
}

export function LazyMount({
  children,
  fallback,
  rootMargin = '240px',
  className,
  dataAttributes,
  onAttach,
}: LazyMountProps): ReactElement {
  const store = useStable(() => createVisibilityStore(rootMargin, onAttach))
  const visible = useSyncExternalStore(store.subscribe, store.getSnapshot, store.getServerSnapshot)

  return (
    <div ref={store.attach} className={className} {...dataAttributes}>
      {visible ? children : fallback}
    </div>
  )
}
