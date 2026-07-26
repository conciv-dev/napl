import {useCallback, useMemo, type ReactElement} from 'react'
import {PlaygroundShell, type PlaygroundFile} from '@napl-lang/editor'
import '@napl-lang/editor/styles.css'
import {RotateCcw, Wand2} from 'lucide-react'
import {parseFrontmatterDiagnostics} from '@/lib/napl-wasm.browser'
import {promptFileName} from '@/lib/tutorial'
import type {LessonDraftController} from '@/lib/lesson-draft/controller-types'
import {ReplayPlayground} from '@/components/replay/replay-playground'
import {Button} from '@/components/ui/button'
import {ObjectiveBar} from './objective-bar'

export interface TutorialPlaygroundProps {
  objective: string
  engine: 'none' | 'replay' | 'live'
  completeOnVisit: boolean
  controller: LessonDraftController
}

export function TutorialPlayground({
  objective,
  engine,
  completeOnVisit,
  controller,
}: TutorialPlaygroundProps): ReactElement {
  const {lesson, files, activeFile, results, complete, wasmReady, draftTooLarge, setFile, setActiveFile, solve, reset} =
    controller

  const playgroundFiles = useMemo<PlaygroundFile[]>(() => {
    if (!lesson) return []
    return lesson.files.map((file) => ({
      name: file.name,
      language: file.language,
      content: files[file.name] ?? '',
      readOnly: file.language !== 'napl',
    }))
  }, [lesson, files])

  const diagnostics = useCallback(
    (content: string) => (wasmReady ? parseFrontmatterDiagnostics(content) : []),
    [wasmReady],
  )

  const ready = lesson !== undefined && Object.keys(files).length > 0
  const hasPromptFile = lesson?.files.some((file) => file.language === 'napl') ?? false

  if (engine === 'replay' && lesson?.replay) {
    return (
      <ReplayPlayground
        fixture={lesson.replay.fixture}
        checks={[...lesson.checks]}
        objective={objective}
        controller={{initialPlayed: controller.replay, onHistoryChange: controller.setReplay}}
      />
    )
  }

  return (
    <div className="flex flex-col gap-3">
      <ObjectiveBar objective={objective} results={[...results]} complete={complete} readingLesson={completeOnVisit} />
      {ready && hasPromptFile ? (
        <div className="flex items-center gap-2">
          <Button type="button" variant="outline" size="sm" onClick={solve}>
            <Wand2 />
            Solve
          </Button>
          <Button type="button" variant="ghost" size="sm" onClick={reset}>
            <RotateCcw />
            Reset
          </Button>
        </div>
      ) : null}
      {draftTooLarge ? (
        <p role="status" aria-live="polite" className="text-xs leading-relaxed text-fd-muted-foreground">
          This draft is too large to keep in the link. It stays here while you edit, but a refresh or a shared link will
          not include it.
        </p>
      ) : null}
      {ready && lesson ? (
        <PlaygroundShell
          title={promptFileName(lesson.files)}
          files={playgroundFiles}
          activeFile={activeFile}
          theme="dark"
          onActiveFileChange={setActiveFile}
          onFileChange={setFile}
          diagnostics={diagnostics}
          output={
            engine === 'none' ? (
              <div className="napl-playground__placeholder">
                This is the prompt itself. The toolchain checks it live as you edit. Later, in Part 2, you load a local
                model and watch the agent generate the code right here.
              </div>
            ) : undefined
          }
        />
      ) : (
        <div className="napl-playground dark">
          <div className="napl-playground__chrome">
            <div className="napl-playground__dots" aria-hidden>
              <span />
              <span />
              <span />
            </div>
          </div>
          <div className="napl-playground__body">
            <div className="napl-playground__placeholder" style={{padding: '16px'}}>
              Loading the editor…
            </div>
          </div>
        </div>
      )}
    </div>
  )
}
