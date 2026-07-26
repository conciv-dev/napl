import {Suspense, lazy, type ReactElement, type ReactNode} from 'react'
import {useSuspenseQuery} from '@tanstack/react-query'
import {CHROME, DOT, DOT_AMBER, DOT_GREEN, DOT_RED, DOTS, PLACEHOLDER, PLAYGROUND, TITLE} from '@napl-lang/editor'
import {loadShowcaseModule} from '@/lib/fixtures'
import {LazyMount} from '@/lib/lazy-mount'

export interface NaplPlaygroundProps {
  module: string
  compact?: boolean
  speed?: number
  fallback?: ReactNode
}

const NaplPlaygroundClient = lazy(() =>
  import('./napl-playground-impl').then((module) => ({default: module.NaplPlaygroundClient})),
)

function PlaygroundData({module, compact, speed}: {module: string; compact: boolean; speed: number}): ReactElement {
  const {data} = useSuspenseQuery({
    queryKey: ['showcase-module', module],
    queryFn: () => loadShowcaseModule(module),
    staleTime: Number.POSITIVE_INFINITY,
  })
  return <NaplPlaygroundClient module={data} compact={compact} speed={speed} />
}

export function NaplPlayground({module, compact = false, speed = 1, fallback}: NaplPlaygroundProps): ReactElement {
  const resolvedFallback = fallback ?? <PlaygroundFallback module={module} />

  return (
    <LazyMount className="block" dataAttributes={{'data-playground-mount': module}} fallback={resolvedFallback}>
      <Suspense fallback={resolvedFallback}>
        <PlaygroundData module={module} compact={compact} speed={speed} />
      </Suspense>
    </LazyMount>
  )
}

function PlaygroundFallback({module}: {module: string}): ReactElement {
  return (
    <div className={PLAYGROUND} data-napl-surface data-playground-fallback={module}>
      <div className={CHROME}>
        <div className={DOTS} aria-hidden="true">
          <span className={`${DOT} ${DOT_RED}`} />
          <span className={`${DOT} ${DOT_AMBER}`} />
          <span className={`${DOT} ${DOT_GREEN}`} />
        </div>
        <span className={TITLE}>{module}.napl</span>
      </div>
      <div>
        <div className={`${PLACEHOLDER} p-4`}>Loading interactive playground…</div>
      </div>
    </div>
  )
}
