import type {ReactElement} from 'react'
import {Popover, PopoverContent, PopoverTrigger} from 'fumadocs-ui/components/ui/popover'
import {buttonVariants} from 'fumadocs-ui/components/ui/button'
import {DynamicCodeBlock} from 'fumadocs-ui/components/dynamic-codeblock'
import {cn} from '@/lib/utils'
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

const fileTitle = (file: ReferenceFileRef): string =>
  `${file.path}${file.lines ? `:${file.lines[0]}-${file.lines[1]}` : ''}`

function FileRefRow({file}: {file: ReferenceFileRef}): ReactElement {
  return (
    <div className="border-b border-[var(--fd-border)] py-2 last:border-b-0 last:pb-0">
      {file.claim === 'whole' || file.preview === null ? (
        <div className="px-1 py-1 text-xs font-medium text-[var(--fd-muted-foreground)]">{fileTitle(file)}</div>
      ) : (
        <DynamicCodeBlock lang={shikiLangForPath(file.path)} code={file.preview} codeblock={{title: fileTitle(file)}} />
      )}
      <a
        href={githubUrl(file.path, file.lines)}
        target="_blank"
        rel="noreferrer"
        className="block px-1 py-2 text-sm text-[var(--fd-primary)] underline underline-offset-2"
      >
        Open {file.path} on GitHub
      </a>
    </div>
  )
}

export function ReferenceSourceHover({files}: ReferenceSourceHoverProps): ReactElement | null {
  if (files.length === 0) return null
  const label = files.length === 1 && files[0] ? fileTitle(files[0]) : `${files.length} owned files`

  return (
    <>
      <Popover>
        <PopoverTrigger
          aria-label={`View source: ${label}`}
          className={cn(
            buttonVariants({color: 'secondary', size: 'sm'}),
            'mb-3 w-fit motion-reduce:transition-none print:hidden',
          )}
        >
          View source · {label}
        </PopoverTrigger>
        <PopoverContent
          side="bottom"
          align="start"
          className="w-[min(32rem,calc(100vw-2rem))] max-h-96 overflow-x-hidden overflow-y-auto"
        >
          {files.map((file) => (
            <FileRefRow key={`${file.path}:${file.lines?.join('-') ?? 'whole'}`} file={file} />
          ))}
        </PopoverContent>
      </Popover>
      <div className="hidden print:mb-3 print:block print:rounded-[8px] print:border print:border-[var(--fd-border)] print:px-2">
        {files.map((file) => (
          <FileRefRow key={`print-${file.path}:${file.lines?.join('-') ?? 'whole'}`} file={file} />
        ))}
      </div>
    </>
  )
}
