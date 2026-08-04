import {useMemo, type ReactElement, type ReactNode} from 'react'
import {useQuery} from '@tanstack/react-query'
import {Callout} from 'fumadocs-ui/components/callout'
import {loadShowcaseModule} from '@/lib/fixtures'
import type {ShowcaseModule} from '@/lib/fixtures'
import {NaplPlaygroundClient} from '@/components/playground/napl-playground-impl'
import {Button} from '@/components/ui/button'
import {NaplExampleSkeleton} from './napl-example-skeleton'

export interface InlineFile {
  name: string
  content: string
}

export interface NaplExampleImplProps {
  module?: string
  files?: InlineFile[]
  compact?: boolean
  readOnly?: boolean
  showGen?: boolean
}

const synthModule = (files: InlineFile[]): ShowcaseModule => {
  const prompt = files.find((f) => f.name.endsWith('.napl') || f.name.endsWith('.🧑')) ?? files[0]
  const promptName = prompt?.name ?? 'example.napl'
  const promptContent = prompt?.content ?? ''
  const generated = files.filter((f) => f !== prompt)
  return {
    module: promptName.replace(/\.(napl|🧑)$/, ''),
    collection: 'example',
    target: '',
    targets: [],
    prompt: {file: promptName, path: promptName, content: promptContent},
    promptAtGen: null,
    summary: '',
    files: generated.map((f) => ({
      path: f.name,
      journalPath: f.name,
      content: f.content,
      language: 'text',
    })),
    attribution: [],
    attributionYaml: '',
    mapl: [],
    maplContent: '',
    maplFile: '',
    journal: [],
    lock: [],
    session: {task: '', files: {[promptName]: promptContent}, events: []},
  }
}

function ExampleNotice({title, children}: {title: string; children: ReactNode}): ReactElement {
  return (
    <Callout type="error" title={title} className="my-0">
      {children}
    </Callout>
  )
}

const isMissingFromBuild = (error: unknown): boolean =>
  error instanceof Error && error.message.startsWith('unknown fixture module:')

export function NaplExampleClient({
  module: moduleName,
  files,
  compact = true,
  readOnly = false,
  showGen = false,
}: NaplExampleImplProps): ReactElement {
  const inline = useMemo(() => (files ? synthModule(files) : null), [files])
  const query = useQuery({
    queryKey: ['showcase-module', moduleName],
    queryFn: () => {
      if (!moduleName) throw new Error('missing module')
      return loadShowcaseModule(moduleName)
    },
    enabled: Boolean(moduleName) && !inline && typeof window !== 'undefined',
    staleTime: Number.POSITIVE_INFINITY,
    retry: false,
  })

  const data = inline ?? query.data ?? null
  if (!data) {
    if (query.isError) {
      const missing = isMissingFromBuild(query.error)
      return (
        <ExampleNotice title="This example did not load">
          <span className="block">
            {moduleName ? `The example "${moduleName}" could not be read. ` : 'The example could not be read. '}
            {missing ? 'It is not part of this build.' : 'It did not finish downloading.'}
          </span>
          {missing ? null : (
            <Button type="button" variant="outline" size="sm" className="mt-3" onClick={() => window.location.reload()}>
              Reload the page
            </Button>
          )}
        </ExampleNotice>
      )
    }
    if (!moduleName) {
      return (
        <ExampleNotice title="This example has no source">Nothing was given for this example to show.</ExampleNotice>
      )
    }
    return <NaplExampleSkeleton />
  }

  return (
    <div
      className="[&_[data-napl-surface]_.cm-editor]:max-h-[440px]! [&_[data-napl-surface]]:shadow-[0_6px_18px_-12px_rgba(15,23,42,0.22)] [&_[data-testid=napl-playground-output]]:hidden"
      data-testid="napl-example"
    >
      <NaplPlaygroundClient key={data.module} module={data} compact={compact} readOnly={readOnly} showGen={showGen} />
    </div>
  )
}
