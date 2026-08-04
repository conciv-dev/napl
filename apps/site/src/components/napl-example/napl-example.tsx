import {Suspense, lazy, type ReactElement, type ReactNode} from 'react'
import {ClientOnly} from '@tanstack/react-router'
import {LazyMount} from '@/lib/lazy-mount'
import {loadShowcaseModule} from '@/lib/fixtures'
import {NaplExampleSkeleton} from './napl-example-skeleton'
import type {InlineFile} from './napl-example-impl'

const warmed = new Set<string | undefined>()

const warmNow = (moduleName: string | undefined): void => {
  void import('./napl-example-impl').catch(() => undefined)
  if (moduleName) void loadShowcaseModule(moduleName).catch(() => undefined)
}

const scheduleIdle = (run: () => void): void => {
  if (typeof window.requestIdleCallback === 'function') {
    window.requestIdleCallback(run)
    return
  }
  window.setTimeout(run, 200)
}

const warmOnIdle = (moduleName: string | undefined): void => {
  if (typeof window === 'undefined') return
  if (warmed.has(moduleName)) return
  warmed.add(moduleName)
  scheduleIdle(() => warmNow(moduleName))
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

const rawSource = (props: NaplExampleProps): string | null => {
  if (typeof props.code === 'string') return props.code
  if (typeof props.children === 'string') return props.children
  return null
}

const resolveFiles = (props: NaplExampleProps): InlineFile[] | undefined => {
  if (props.files) return props.files
  const raw = rawSource(props)
  if (raw === null) return undefined
  return [{name: props.filename ?? 'example.napl', content: toText(raw)}]
}

const firstFile = (files: InlineFile[] | undefined): InlineFile | undefined => files?.[0]

const fallbackTitle = (filename: string | undefined, files: InlineFile[] | undefined): string | undefined =>
  filename ?? firstFile(files)?.name

const fallbackName = (filename: string | undefined, files: InlineFile[] | undefined): string =>
  fallbackTitle(filename, files) ?? 'example.napl'

const exampleSlug = (module: string | undefined, filename: string | undefined): string =>
  module ?? filename ?? 'snippet'

interface ExampleFallbackProps {
  files: InlineFile[] | undefined
  filename: string | undefined
}

function ExampleFallback({files, filename}: ExampleFallbackProps): ReactElement {
  const source = firstFile(files)?.content ?? ''
  if (!source) return <NaplExampleSkeleton />
  return (
    <ClientOnly fallback={<NaplExampleSkeleton />}>
      <Suspense fallback={<NaplExampleSkeleton />}>
        <NaplExampleFallback
          code={source}
          name={fallbackName(filename, files)}
          title={fallbackTitle(filename, files)}
        />
      </Suspense>
    </ClientOnly>
  )
}

export function NaplExample(props: NaplExampleProps): ReactElement {
  const {module, filename} = props
  const inlineFiles = resolveFiles(props)
  const warmKey = inlineFiles ? undefined : module
  const fallback = <ExampleFallback files={inlineFiles} filename={filename} />

  return (
    <LazyMount
      className="block my-5"
      dataAttributes={{'data-napl-example': exampleSlug(module, filename)}}
      fallback={fallback}
      onAttach={() => warmOnIdle(warmKey)}
    >
      <Suspense fallback={fallback}>
        <NaplExampleClient
          module={module}
          files={inlineFiles}
          compact={props.compact}
          readOnly={props.readOnly}
          showGen={props.showGen}
        />
      </Suspense>
    </LazyMount>
  )
}
