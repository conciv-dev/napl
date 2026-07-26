import {useMemo, type ReactElement} from 'react'
import {useQuery} from '@tanstack/react-query'
import {loadShowcaseModule} from '@/lib/fixtures'
import type {ShowcaseModule} from '@/lib/fixtures'
import {NaplPlaygroundClient} from '@/components/playground/napl-playground-impl'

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
  })

  const data = inline ?? query.data ?? null
  if (!data) {
    return <div className="p-4 text-[13px] text-[var(--fd-muted-foreground)] bg-[var(--fd-card)]">Loading example…</div>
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
