import {useState, type ReactElement, type ReactNode} from 'react'
import {NaplEditor, type HighlightRange} from './napl-editor.tsx'
import type {DiagnosticsSource, HoverSource} from './editor-extensions.ts'
import {languageForFilename, type EditorLanguage} from './languages.ts'
import type {EditorTheme} from './editor-theme.ts'
import {
  CHROME,
  DOT,
  DOT_AMBER,
  DOT_GREEN,
  DOT_RED,
  DOTS,
  EDITOR_PANE,
  MARGIN_PANE,
  PLACEHOLDER,
  PLAYGROUND,
  SHELL_TAB,
  SHELL_TAB_KIND,
  SHELL_TAB_NAME,
  SHELL_TABS,
  TITLE,
} from './playground-classes.ts'

export type PlaygroundLanguage = 'napl' | 'source' | 'mapl'

export interface PlaygroundFile {
  name: string
  language?: PlaygroundLanguage
  content: string
  readOnly?: boolean
}

export interface PlaygroundShellProps {
  files: PlaygroundFile[]
  activeFile?: string
  onActiveFileChange?: (name: string) => void
  onFileChange?: (name: string, content: string) => void
  diagnostics?: DiagnosticsSource
  hover?: HoverSource
  highlightRanges?: HighlightRange[]
  theme?: EditorTheme
  output?: ReactNode
  title?: string
}

const editorLanguageForFile = (file: PlaygroundFile): EditorLanguage => {
  if (file.language === 'napl') return 'napl'
  if (file.language === 'mapl') return 'mapl'
  return languageForFilename(file.name)
}

const languageLabel = (language: PlaygroundLanguage | undefined): string => {
  switch (language) {
    case 'mapl':
      return 'machine'
    case 'source':
      return 'generated'
    default:
      return 'prompt'
  }
}

export const PlaygroundShell = ({
  files,
  activeFile,
  onActiveFileChange,
  onFileChange,
  diagnostics,
  hover,
  highlightRanges,
  theme = 'dark',
  output,
  title,
}: PlaygroundShellProps): ReactElement => {
  const fallback = files[0]?.name ?? ''
  const [internalActive, setInternalActive] = useState(fallback)
  const active = activeFile ?? internalActive
  const current = files.find((file) => file.name === active) ?? files[0]

  const selectFile = (name: string): void => {
    if (activeFile === undefined) {
      setInternalActive(name)
    }
    onActiveFileChange?.(name)
  }

  const isPrompt = (current?.language ?? 'napl') === 'napl'

  return (
    <div className={`${PLAYGROUND} dark`} data-napl-surface>
      <div className={CHROME}>
        <div className={DOTS} aria-hidden="true">
          <span className={`${DOT} ${DOT_RED}`} />
          <span className={`${DOT} ${DOT_AMBER}`} />
          <span className={`${DOT} ${DOT_GREEN}`} />
        </div>
        {title ? <span className={TITLE}>{title}</span> : null}
      </div>
      <div className={SHELL_TABS} role="tablist">
        {files.map((file) => (
          <button
            type="button"
            key={file.name}
            role="tab"
            aria-selected={file.name === current?.name}
            data-language={file.language ?? 'napl'}
            className={SHELL_TAB}
            onClick={() => selectFile(file.name)}
          >
            <span className={SHELL_TAB_KIND}>{languageLabel(file.language)}</span>
            <span className={SHELL_TAB_NAME}>{file.name}</span>
          </button>
        ))}
      </div>
      <div>
        <div className={EDITOR_PANE}>
          {current ? (
            <NaplEditor
              key={current.name}
              value={current.content}
              readOnly={current.readOnly ?? !isPrompt}
              language={editorLanguageForFile(current)}
              theme={theme}
              diagnostics={isPrompt ? diagnostics : undefined}
              hover={hover}
              highlightRanges={highlightRanges}
              onChange={(next) => onFileChange?.(current.name, next)}
            />
          ) : null}
        </div>
        <div className={MARGIN_PANE} data-testid="napl-playground-output">
          {output ?? <div className={PLACEHOLDER}>Output appears here.</div>}
        </div>
      </div>
    </div>
  )
}
