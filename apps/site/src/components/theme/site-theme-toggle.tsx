import {Moon, Sun} from 'lucide-react'
import {useRouter} from '@tanstack/react-router'
import {Button} from '@/components/ui/button'
import {updatePrefs} from '@/server/session'
import {useStable} from '@/lib/use-stable'
import {THEME_TOGGLE_BRIDGE_SCRIPT, useThemeToggleBridge} from './toggle-bridge'

type Router = ReturnType<typeof useRouter>

function createReplayPending(router: Router): () => void {
  return () => {
    const target = document.documentElement.classList.contains('dark') ? 'dark' : 'light'
    void updatePrefs({data: {theme: target}}).then(
      () => router.invalidate(),
      () => router.invalidate(),
    )
  }
}

export function SiteThemeToggle() {
  const router = useRouter()
  const replayPending = useStable(() => createReplayPending(router))
  useThemeToggleBridge(replayPending)

  return (
    <>
      <Button
        data-theme-toggle
        type="button"
        variant="ghost"
        size="icon"
        aria-label="Toggle theme"
        className="rounded-full border border-fd-border"
        onClick={() => {
          const wasDark = document.documentElement.classList.contains('dark')
          const next = wasDark ? 'light' : 'dark'
          document.documentElement.classList.toggle('dark', next === 'dark')
          void updatePrefs({data: {theme: next}}).then(
            () => router.invalidate(),
            () => {
              document.documentElement.classList.toggle('dark', wasDark)
              return router.invalidate()
            },
          )
        }}
      >
        <Sun className="size-[18px] dark:hidden" />
        <Moon className="hidden size-[18px] dark:block" />
      </Button>
      <script suppressHydrationWarning dangerouslySetInnerHTML={{__html: THEME_TOGGLE_BRIDGE_SCRIPT}} />
    </>
  )
}
