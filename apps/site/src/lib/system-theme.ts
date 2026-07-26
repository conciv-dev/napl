import {useSyncExternalStore} from 'react'
import type {ResolvedTheme} from '@/components/theme/theme-context'

const QUERY = '(prefers-color-scheme: dark)'

function subscribe(onChange: () => void): () => void {
  const media = window.matchMedia(QUERY)
  media.addEventListener('change', onChange)
  return () => media.removeEventListener('change', onChange)
}

function getSnapshot(): ResolvedTheme {
  return window.matchMedia(QUERY).matches ? 'dark' : 'light'
}

function getServerSnapshot(): ResolvedTheme {
  return 'light'
}

export function useSystemTheme(): ResolvedTheme {
  return useSyncExternalStore(subscribe, getSnapshot, getServerSnapshot)
}
