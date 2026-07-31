import type {ReactElement} from 'react'
import {Popover, PopoverContent, PopoverTrigger} from '@/components/ui/popover'
import {DynamicCodeBlock} from 'fumadocs-ui/components/dynamic-codeblock'
import {gitConfig} from '@/lib/shared'
import {referenceGitSha, type ReferenceFileRef} from '@/lib/reference'

export interface ReferenceSourceHoverProps {
  files: ReferenceFileRef[]
}

const githubUrl = (path: string, lines: [number, number] | null): string => {
  const base = `https://github.com/${gitConfig.user}/${gitConfig.repo}/blob/${referenceGitSha()}/${path}`
  return lines ? `${base}#L${lines[0]}-L${lines[1]}` : base
}

const LANG_BY_EXTENSION: Record<string, string> = {
  rs: 'rust',
  ts: 'typescript',
  tsx: 'typescript',
  js: 'javascript',
  jsx: 'javascript',
  toml: 'toml',
  json: 'json',
}

const shikiLangForPath = (path: string): string => {
  const extension = path.split('.').at(-1) ?? ''
  return LANG_BY_EXTENSION[extension] ?? 'text'
}

function FileRefRow({file}: {file: ReferenceFileRef}): ReactElement {
  return (
    <div className="border-b border-[var(--fd-border)] last:border-b-0">
      <div className="px-3 py-2 text-xs font-medium text-[var(--fd-muted-foreground)]">
        {file.path}
        {file.lines ? `:${file.lines[0]}-${file.lines[1]}` : ''}
      </div>
      {file.claim === 'whole' || file.preview === null ? null : (
        <DynamicCodeBlock
          lang={shikiLangForPath(file.path)}
          code={file.preview}
          codeblock={{className: 'my-0 rounded-none border-0'}}
        />
      )}
      <a
        href={githubUrl(file.path, file.lines)}
        target="_blank"
        rel="noreferrer"
        className="block px-3 py-2 text-sm text-[var(--fd-primary)] underline underline-offset-2"
      >
        Open {file.path} on GitHub
      </a>
    </div>
  )
}

export function ReferenceSourceHover({files}: ReferenceSourceHoverProps): ReactElement | null {
  if (files.length === 0) return null
  const label =
    files.length === 1
      ? `${files[0]?.path}${files[0]?.lines ? `:${files[0].lines[0]}-${files[0].lines[1]}` : ''}`
      : `${files.length} owned files`

  return (
    <>
      <Popover>
        <PopoverTrigger
          render={
            <button
              type="button"
              aria-label={`View source: ${label}`}
              className="mb-3 inline-flex w-fit items-center gap-1.5 rounded-full border border-[var(--fd-border)] bg-[var(--fd-card)] px-3 py-1 text-xs text-[var(--fd-muted-foreground)] transition-colors hover:text-[var(--fd-foreground)] motion-reduce:transition-none print:hidden"
            />
          }
        >
          View source · {label}
        </PopoverTrigger>
        <PopoverContent side="bottom" align="start" className="w-[min(32rem,calc(100vw-2rem))] overflow-hidden p-0">
          <div className="max-h-96 overflow-x-hidden overflow-y-auto">
            {files.map((file) => (
              <FileRefRow key={`${file.path}:${file.lines?.join('-') ?? 'whole'}`} file={file} />
            ))}
          </div>
        </PopoverContent>
      </Popover>
      <div className="hidden print:mb-3 print:block print:rounded-[8px] print:border print:border-[var(--fd-border)]">
        {files.map((file) => (
          <FileRefRow key={`print-${file.path}:${file.lines?.join('-') ?? 'whole'}`} file={file} />
        ))}
      </div>
    </>
  )
}
