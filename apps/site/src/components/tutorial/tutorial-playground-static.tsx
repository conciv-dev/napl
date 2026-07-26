import '@napl-lang/editor/styles.css'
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
} from '@napl-lang/editor'
import {useId, type ReactElement, type ReactNode} from 'react'
import {StaticEditor} from '@/components/playground/static-editor'

export interface TutorialStaticFile {
  name: string
  language: 'napl' | 'source' | 'mapl'
  content: string
}

export interface TutorialStaticData {
  title: string
  files: TutorialStaticFile[]
}

const languageLabel = (language: TutorialStaticFile['language']): string => {
  if (language === 'mapl') return 'machine'
  if (language === 'source') return 'generated'
  return 'prompt'
}

const activeIndexOf = (files: TutorialStaticFile[]): number => {
  const promptIndex = files.findIndex((file) => file.language === 'napl')
  return promptIndex >= 0 ? promptIndex : 0
}

export function TutorialPlaygroundStatic({data, output}: {data: TutorialStaticData; output?: ReactNode}): ReactElement {
  const editorId = useId()
  const activeIndex = activeIndexOf(data.files)
  const active = data.files[activeIndex]

  return (
    <div className={`${PLAYGROUND} dark`} data-napl-surface role="region" aria-label="Lesson example">
      <div className={CHROME}>
        <div className={DOTS} aria-hidden="true">
          <span className={`${DOT} ${DOT_RED}`} />
          <span className={`${DOT} ${DOT_AMBER}`} />
          <span className={`${DOT} ${DOT_GREEN}`} />
        </div>
        {data.title ? <span className={TITLE}>{data.title}</span> : null}
      </div>
      <div className={SHELL_TABS} role="tablist">
        {data.files.map((file, index) => (
          <button
            type="button"
            key={file.name}
            role="tab"
            aria-selected={index === activeIndex}
            aria-controls={editorId}
            tabIndex={index === activeIndex ? 0 : -1}
            data-language={file.language}
            className={SHELL_TAB}
          >
            <span className={SHELL_TAB_KIND}>{languageLabel(file.language)}</span>
            <span className={SHELL_TAB_NAME}>{file.name}</span>
          </button>
        ))}
      </div>
      <div>
        <div id={editorId} className={EDITOR_PANE}>
          {active ? <StaticEditor content={active.content} /> : null}
        </div>
        <div className={MARGIN_PANE}>{output ?? <div className={PLACEHOLDER}>Output appears here.</div>}</div>
      </div>
    </div>
  )
}
