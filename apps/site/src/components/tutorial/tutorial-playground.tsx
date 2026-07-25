import {useCallback, useEffect, useMemo, useRef, useState, type ReactElement} from 'react'
import {
  allPass,
  PlaygroundShell,
  runChecks,
  type CheckInput,
  type CheckResult,
  type PlaygroundFile,
} from '@napl-lang/editor'
import '@napl-lang/editor/styles.css'
import {parse as parseYaml} from 'yaml'
import {RotateCcw, Wand2} from 'lucide-react'
import {ensureNaplWasm, parseFrontmatterDiagnostics} from '@/lib/napl-wasm.browser'
import {loadTutorialLesson, promptFileName, type TutorialLessonData} from '@/lib/tutorial'
import {Button} from '@/components/ui/button'
import {ObjectiveBar} from './objective-bar'

export interface TutorialPlaygroundProps {
  lessonId: string
  objective: string
  engine: 'none' | 'replay' | 'live'
  completeOnVisit: boolean
  savedFiles: Record<string, string> | undefined
  savedSolved: boolean | undefined
  savedFilesReady: boolean
  onComplete: (lessonId: string) => void
  onFilesChange: (lessonId: string, files: Record<string, string>, solved: boolean) => void
  onReset: (lessonId: string) => void
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value)

const parseFrontmatterBlock = (content: string): Record<string, unknown> | null => {
  const match = /^---\r?\n([\s\S]*?)\r?\n---/.exec(content)
  if (!match) return null
  try {
    const parsed: unknown = parseYaml(match[1] ?? '')
    return isRecord(parsed) ? parsed : null
  } catch {
    return null
  }
}

const fileRecordFrom = (lesson: TutorialLessonData): Record<string, string> => {
  const record: Record<string, string> = {}
  for (const file of lesson.files) record[file.name] = file.content
  return record
}

const filesMatchSolution = (files: Record<string, string>, solution: Record<string, string>): boolean =>
  Object.entries(solution).every(([name, content]) => files[name] === content)

export function TutorialPlayground({
  lessonId,
  objective,
  engine,
  completeOnVisit,
  savedFiles,
  savedSolved,
  savedFilesReady,
  onComplete,
  onFilesChange,
  onReset,
}: TutorialPlaygroundProps): ReactElement {
  const [lesson, setLesson] = useState<TutorialLessonData | null>(null)
  const [wasmReady, setWasmReady] = useState(false)
  const [files, setFiles] = useState<Record<string, string>>({})
  const [activeFile, setActiveFile] = useState('')
  const [solved, setSolved] = useState(false)
  const [results, setResults] = useState<CheckResult[]>([])
  const [seeded, setSeeded] = useState(false)

  const onCompleteRef = useRef(onComplete)
  onCompleteRef.current = onComplete
  const onFilesChangeRef = useRef(onFilesChange)
  onFilesChangeRef.current = onFilesChange
  const savedFilesRef = useRef(savedFiles)
  savedFilesRef.current = savedFiles
  const savedSolvedRef = useRef(savedSolved)
  savedSolvedRef.current = savedSolved
  const completedRef = useRef(false)

  useEffect(() => {
    let active = true
    void ensureNaplWasm().then(() => {
      if (active) setWasmReady(true)
    })
    return () => {
      active = false
    }
  }, [])

  useEffect(() => {
    let active = true
    void loadTutorialLesson(lessonId).then((loaded) => {
      if (!active) return
      setLesson(loaded)
      setActiveFile(promptFileName(loaded.files))
    })
    return () => {
      active = false
    }
  }, [lessonId])

  useEffect(() => {
    if (!lesson || !savedFilesReady || seeded) return
    const saved = savedFilesRef.current
    const hasSaved = saved !== undefined && Object.keys(saved).length > 0
    setFiles(hasSaved ? saved : fileRecordFrom(lesson))
    setSolved(hasSaved ? (savedSolvedRef.current ?? false) : false)
    setSeeded(true)
  }, [lesson, savedFilesReady, seeded])

  const recompute = useCallback(
    (current: Record<string, string>, currentLesson: TutorialLessonData, solvedFlag: boolean): CheckResult[] => {
      if (!wasmReady) return currentLesson.checks.map((check) => ({id: check.id, label: check.label, pass: false}))
      const promptName = promptFileName(currentLesson.files)
      const promptContent = current[promptName] ?? ''
      const input: CheckInput = {
        files: current,
        diagnostics: parseFrontmatterDiagnostics(promptContent),
        frontmatter: parseFrontmatterBlock(promptContent),
        mapl: [],
        lastRun: null,
        editedSinceSolve: !solvedFlag || !filesMatchSolution(current, currentLesson.solution),
      }
      return runChecks(currentLesson.checks, input)
    },
    [wasmReady],
  )

  useEffect(() => {
    if (!lesson || !seeded) return undefined
    const handle = setTimeout(() => {
      setResults(recompute(files, lesson, solved))
    }, 300)
    return () => clearTimeout(handle)
  }, [files, lesson, seeded, solved, recompute])

  useEffect(() => {
    if (lesson && seeded) onFilesChangeRef.current(lessonId, files, solved)
  }, [files, lesson, seeded, lessonId, solved])

  const complete = useMemo(() => {
    if (!lesson) return false
    if (completeOnVisit) return true
    return results.length > 0 && allPass(results)
  }, [lesson, completeOnVisit, results])

  useEffect(() => {
    if (complete && !completedRef.current) {
      completedRef.current = true
      onCompleteRef.current(lessonId)
    }
  }, [complete, lessonId])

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

  const handleFileChange = useCallback((name: string, content: string) => {
    setFiles((current) => ({...current, [name]: content}))
  }, [])

  const handleSolve = useCallback(() => {
    if (!lesson) return
    setFiles((current) => ({...current, ...lesson.solution}))
    setSolved(true)
  }, [lesson])

  const handleReset = useCallback(() => {
    if (!lesson) return
    setFiles(fileRecordFrom(lesson))
    setSolved(false)
    onReset(lessonId)
  }, [lesson, lessonId, onReset])

  const hasPromptFile = lesson?.files.some((file) => file.language === 'napl') ?? false

  return (
    <div className="flex flex-col gap-3">
      <ObjectiveBar objective={objective} results={results} complete={complete} readingLesson={completeOnVisit} />
      {lesson && hasPromptFile ? (
        <div className="flex items-center gap-2">
          <Button type="button" variant="outline" size="sm" onClick={handleSolve}>
            <Wand2 />
            Solve
          </Button>
          <Button type="button" variant="ghost" size="sm" onClick={handleReset}>
            <RotateCcw />
            Reset
          </Button>
        </div>
      ) : null}
      {lesson ? (
        <PlaygroundShell
          title={promptFileName(lesson.files)}
          files={playgroundFiles}
          activeFile={activeFile}
          theme="dark"
          onActiveFileChange={setActiveFile}
          onFileChange={handleFileChange}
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
