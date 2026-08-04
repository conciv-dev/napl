import {Suspense, lazy, type ReactElement, type ReactNode} from 'react'
import {ClientOnly} from '@tanstack/react-router'
import {LazyMount} from '@/lib/lazy-mount'
import {loadShowcaseModule} from '@/lib/fixtures'
import {NaplExampleSkeleton} from './napl-example-skeleton'
import type {InlineFile} from './napl-example-impl'

const warmed = new Set<string>()

const warmNow = (moduleName: string | undefined): void => {
  void import('./napl-example-impl').catch(() => undefined)
  if (moduleName) void loadShowcaseModule(moduleName).catch(() => undefined)
}

const warmOnIdle = (moduleName: string | undefined): void => {
  if (typeof window === 'undefined') return
  const key = moduleName ?? '<inline>'
  if (warmed.has(key)) return
  warmed.add(key)
  const run = (): void => warmNow(moduleName)
  if (typeof window.requestIdleCallback === 'function') window.requestIdleCallback(run)
  else window.setTimeout(run, 200)
}

const NaplExampleClient = lazy(() =>
  import('./napl-example-impl').then((module) => ({default: module.NaplExampleClient})),
)

const NaplExampleFallback = lazy(() =>
  import('./napl-example-fallback').then((module) => ({default: module.NaplExampleFallback})),
)

export interface NaplExampleProps {
  module?: string
  files?: InlineFile[]
  code?: string
  children?: ReactNode
  filename?: string
  compact?: boolean
  readOnly?: boolean
  showGen?: boolean
}

const toText = (value: string): string => value.replace(/\n$/, '')

const resolveFiles = (props: NaplExampleProps): InlineFile[] | undefined => {
  if (props.files) return props.files
  const raw = typeof props.code === 'string' ? props.code : typeof props.children === 'string' ? props.children : null
  if (raw === null) return undefined
  return [{name: props.filename ?? 'example.napl', content: toText(raw)}]
}

export function NaplExample(props: NaplExampleProps): ReactElement {
  const {module, filename} = props
  const inlineFiles = resolveFiles(props)
  const fallbackSource = inlineFiles?.[0]?.content ?? ''
  const fallbackName = filename ?? inlineFiles?.[0]?.name ?? 'example.napl'
  const warmKey = inlineFiles ? undefined : module

  const staticFallback = fallbackSource ? (
    <ClientOnly fallback={<NaplExampleSkeleton />}>
      <Suspense fallback={<NaplExampleSkeleton />}>
        <NaplExampleFallback code={fallbackSource} name={fallbackName} title={filename ?? inlineFiles?.[0]?.name} />
      </Suspense>
    </ClientOnly>
  ) : (
    <NaplExampleSkeleton />
  )

  return (
    <LazyMount
      className="block my-5"
      dataAttributes={{'data-napl-example': module ?? filename ?? 'snippet'}}
      fallback={staticFallback}
      onAttach={() => warmOnIdle(warmKey)}
    >
      <Suspense fallback={staticFallback}>
        <NaplExampleClient
          module={module}
          files={inlineFiles}
          compact={props.compact ?? true}
          readOnly={props.readOnly ?? false}
          showGen={props.showGen ?? false}
        />
      </Suspense>
    </LazyMount>
  )
}
