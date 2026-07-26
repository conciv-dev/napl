import {Suspense, lazy, type ReactElement, type ReactNode} from 'react'
import {ClientOnly} from '@tanstack/react-router'
import {LazyMount} from '@/lib/lazy-mount'
import type {InlineFile} from './napl-example-impl'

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

function ExamplePlaceholder(): ReactElement {
  return (
    <div className="border border-[var(--fd-border)] rounded-[12px] overflow-hidden">
      <div className="p-4 text-[13px] text-[var(--fd-muted-foreground)] bg-[var(--fd-card)]">Loading example…</div>
    </div>
  )
}

export function NaplExample(props: NaplExampleProps): ReactElement {
  const {module, filename} = props
  const inlineFiles = resolveFiles(props)
  const fallbackSource = inlineFiles?.[0]?.content ?? ''
  const fallbackName = filename ?? inlineFiles?.[0]?.name ?? 'example.napl'

  const staticFallback = fallbackSource ? (
    <ClientOnly fallback={<ExamplePlaceholder />}>
      <Suspense fallback={<ExamplePlaceholder />}>
        <NaplExampleFallback code={fallbackSource} name={fallbackName} title={filename ?? inlineFiles?.[0]?.name} />
      </Suspense>
    </ClientOnly>
  ) : (
    <ExamplePlaceholder />
  )

  return (
    <LazyMount
      className="block my-5"
      dataAttributes={{'data-napl-example': module ?? filename ?? 'snippet'}}
      fallback={staticFallback}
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
