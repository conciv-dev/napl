import {Suspense, lazy, type ReactElement, type ReactNode} from 'react'
import {useSuspenseQuery} from '@tanstack/react-query'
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
    <div className="napl-playground" data-playground-fallback={module}>
      <div className="napl-playground__chrome">
        <div className="napl-playground__dots" aria-hidden="true">
          <span />
          <span />
          <span />
        </div>
        <span className="napl-playground__title">{module}.napl</span>
      </div>
      <div className="napl-playground__body">
        <div className="napl-playground__placeholder" style={{padding: '16px'}}>
          Loading interactive playground…
        </div>
      </div>
    </div>
  )
}
