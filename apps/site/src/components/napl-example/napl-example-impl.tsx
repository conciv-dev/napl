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

const isPromptFile = (file: InlineFile): boolean => file.name.endsWith('.napl') || file.name.endsWith('.🧑')

const promptFile = (files: InlineFile[]): InlineFile | undefined => files.find(isPromptFile) ?? files[0]

const promptName = (prompt: InlineFile | undefined): string => prompt?.name ?? 'example.napl'

const promptContent = (prompt: InlineFile | undefined): string => prompt?.content ?? ''

const generatedFile = (file: InlineFile): ShowcaseModule['files'][number] => ({
  path: file.name,
  journalPath: file.name,
  content: file.content,
  language: 'text',
})

const synthModule = (files: InlineFile[]): ShowcaseModule => {
  const prompt = promptFile(files)
  const name = promptName(prompt)
  const content = promptContent(prompt)
  const generated = files.filter((file) => file !== prompt)
  return {
    module: name.replace(/\.(napl|🧑)$/, ''),
    collection: 'example',
    target: '',
    targets: [],
    prompt: {file: name, path: name, content},
    promptAtGen: null,
    summary: '',
    files: generated.map(generatedFile),
    attribution: [],
    attributionYaml: '',
    mapl: [],
    maplContent: '',
    maplFile: '',
    journal: [],
    lock: [],
    session: {task: '', files: {[name]: content}, events: []},
  }
}

const synthOrNull = (files: InlineFile[] | undefined): ShowcaseModule | null => (files ? synthModule(files) : null)

const resolveData = (inline: ShowcaseModule | null, fetched: ShowcaseModule | undefined): ShowcaseModule | null =>
  inline ?? fetched ?? null

const fetchShowcaseModule = (moduleName: string | undefined): Promise<ShowcaseModule> => {
  if (!moduleName) throw new Error('missing module')
  return loadShowcaseModule(moduleName)
}

const showcaseModuleQuery = (moduleName: string | undefined, hasInline: boolean) => ({
  queryKey: ['showcase-module', moduleName],
  queryFn: () => fetchShowcaseModule(moduleName),
  enabled: Boolean(moduleName) && !hasInline && typeof window !== 'undefined',
  staleTime: Number.POSITIVE_INFINITY,
  retry: false,
})

const playgroundFlags = (props: NaplExampleImplProps): {compact: boolean; readOnly: boolean; showGen: boolean} => ({
  compact: props.compact ?? true,
  readOnly: props.readOnly ?? false,
  showGen: props.showGen ?? false,
})

const isMissingFromBuild = (error: unknown): boolean =>
  error instanceof Error && error.message.startsWith('unknown fixture module:')

const readFailure = (moduleName: string | undefined): string =>
  moduleName ? `The example "${moduleName}" could not be read.` : 'The example could not be read.'

function ExampleNotice({title, children}: {title: string; children: ReactNode}): ReactElement {
  return (
    <Callout type="error" title={title} className="my-0">
      {children}
    </Callout>
  )
}

function ReloadPageButton(): ReactElement {
  return (
    <Button type="button" variant="outline" size="sm" className="mt-3" onClick={() => window.location.reload()}>
      Reload the page
    </Button>
  )
}

function ExampleLoadError({moduleName, error}: {moduleName: string | undefined; error: unknown}): ReactElement {
  const missing = isMissingFromBuild(error)
  return (
    <ExampleNotice title="This example did not load">
      <span className="block">
        {readFailure(moduleName)} {missing ? 'It is not part of this build.' : 'It did not finish downloading.'}
      </span>
      {missing ? null : <ReloadPageButton />}
    </ExampleNotice>
  )
}

function ExampleMissingSource(): ReactElement {
  return <ExampleNotice title="This example has no source">Nothing was given for this example to show.</ExampleNotice>
}

interface ExamplePendingProps {
  moduleName: string | undefined
  isError: boolean
  error: unknown
}

function ExamplePending({moduleName, isError, error}: ExamplePendingProps): ReactElement {
  if (isError) return <ExampleLoadError moduleName={moduleName} error={error} />
  if (!moduleName) return <ExampleMissingSource />
  return <NaplExampleSkeleton />
}

export function NaplExampleClient(props: NaplExampleImplProps): ReactElement {
  const {module: moduleName, files} = props
  const inline = useMemo(() => synthOrNull(files), [files])
  const query = useQuery(showcaseModuleQuery(moduleName, Boolean(inline)))
  const data = resolveData(inline, query.data)

  if (!data) return <ExamplePending moduleName={moduleName} isError={query.isError} error={query.error} />

  return (
    <div
      className="[&_[data-napl-surface]_.cm-editor]:max-h-[440px]! [&_[data-napl-surface]]:shadow-[0_6px_18px_-12px_rgba(15,23,42,0.22)] [&_[data-testid=napl-playground-output]]:hidden"
      data-testid="napl-example"
    >
      <NaplPlaygroundClient key={data.module} module={data} {...playgroundFlags(props)} />
    </div>
  )
}
