import {useSyncExternalStore} from 'react'
import {useStable} from '@/lib/use-stable'

interface ThemeToggleBridge {
  pending: boolean
  teardown: () => void
}

declare global {
  interface Window {
    naplThemeToggleBridge?: ThemeToggleBridge
  }
}

export const THEME_TOGGLE_BRIDGE_SCRIPT = `{
  if (!window.naplThemeToggleBridge) {
    var bridge = {pending: false};
    window.naplThemeToggleBridge = bridge;
    var hydrated = function (el) {
      for (var key in el) {
        if (key.indexOf('__reactFiber$') === 0) return true;
      }
      return false;
    };
    var onClick = function (event) {
      var target = event.target;
      var btn = target && target.closest ? target.closest('[data-theme-toggle]') : null;
      if (!btn || hydrated(btn)) return;
      bridge.pending = true;
      var dark = document.documentElement.classList.contains('dark');
      document.documentElement.classList.toggle('dark', !dark);
    };
    bridge.teardown = function () {
      document.removeEventListener('click', onClick, true);
      window.naplThemeToggleBridge = undefined;
    };
    document.addEventListener('click', onClick, true);
  }
}`

const STABLE_SNAPSHOT = 0

function readSnapshot(): number {
  return STABLE_SNAPSHOT
}

function createBridgeSubscribe(replayPending: () => void): () => () => void {
  return () => {
    const bridge = typeof window === 'undefined' ? undefined : window.naplThemeToggleBridge
    if (bridge) {
      const hadPending = bridge.pending
      bridge.pending = false
      bridge.teardown()
      if (hadPending) replayPending()
    }
    return () => {}
  }
}

export function useThemeToggleBridge(replayPending: () => void): void {
  const subscribe = useStable(() => createBridgeSubscribe(replayPending))
  useSyncExternalStore(subscribe, readSnapshot, readSnapshot)
}
