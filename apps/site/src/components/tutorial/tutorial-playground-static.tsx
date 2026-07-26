import '@napl-lang/editor/styles.css'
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

export function TutorialPlaygroundStatic({
  data,
  output,
}: {
  data: TutorialStaticData
  output?: ReactNode
}): ReactElement {
  const editorId = useId()
  const activeIndex = activeIndexOf(data.files)
  const active = data.files[activeIndex]

  return (
    <div className="napl-playground dark" role="region" aria-label="Lesson example">
      <div className="napl-playground__chrome">
        <div className="napl-playground__dots" aria-hidden="true">
          <span />
          <span />
          <span />
        </div>
        {data.title ? <span className="napl-playground__title">{data.title}</span> : null}
      </div>
      <div className="napl-playground__tabs" role="tablist">
        {data.files.map((file, index) => (
          <button
            type="button"
            key={file.name}
            role="tab"
            aria-selected={index === activeIndex}
            aria-controls={editorId}
            tabIndex={index === activeIndex ? 0 : -1}
            data-language={file.language}
            className={
              index === activeIndex ? 'napl-playground__tab napl-playground__tab--active' : 'napl-playground__tab'
            }
          >
            <span className="napl-playground__tab-kind">{languageLabel(file.language)}</span>
            <span className="napl-playground__tab-name">{file.name}</span>
          </button>
        ))}
      </div>
      <div className="napl-playground__body">
        <div id={editorId} className="napl-playground__editor">
          {active ? <StaticEditor content={active.content} /> : null}
        </div>
        <div className="napl-playground__margin">
          {output ?? <div className="napl-playground__placeholder">Output appears here.</div>}
        </div>
      </div>
    </div>
  )
}
