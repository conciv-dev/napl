import {useCallback, useEffect, useState} from 'react'

export interface TutorialProgress {
  completed: string[]
  lastLesson: string
  editorState: Record<string, Record<string, string>>
  solved: Record<string, boolean>
}

const STORAGE_KEY = 'napl-tutorial-v1'

const emptyProgress = (): TutorialProgress => ({
  completed: [],
  lastLesson: '',
  editorState: {},
  solved: {},
})

const isRecord = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value)

const isStringArray = (value: unknown): value is string[] =>
  Array.isArray(value) && value.every((item) => typeof item === 'string')

const parseEditorState = (value: unknown): Record<string, Record<string, string>> => {
  const editorState: Record<string, Record<string, string>> = {}
  if (!isRecord(value)) return editorState
  for (const [lessonId, files] of Object.entries(value)) {
    if (!isRecord(files)) continue
    const fileMap: Record<string, string> = {}
    for (const [name, content] of Object.entries(files)) {
      if (typeof content === 'string') fileMap[name] = content
    }
    editorState[lessonId] = fileMap
  }
  return editorState
}

const parseSolved = (value: unknown): Record<string, boolean> => {
  const flags: Record<string, boolean> = {}
  if (!isRecord(value)) return flags
  for (const [lessonId, flag] of Object.entries(value)) {
    if (typeof flag === 'boolean') flags[lessonId] = flag
  }
  return flags
}

const parseProgress = (raw: string): TutorialProgress => {
  try {
    const parsed: unknown = JSON.parse(raw)
    if (!isRecord(parsed)) return emptyProgress()
    return {
      completed: isStringArray(parsed.completed) ? parsed.completed : [],
      lastLesson: typeof parsed.lastLesson === 'string' ? parsed.lastLesson : '',
      editorState: parseEditorState(parsed.editorState),
      solved: parseSolved(parsed.solved),
    }
  } catch {
    return emptyProgress()
  }
}

const readProgress = (): TutorialProgress => {
  if (typeof window === 'undefined') return emptyProgress()
  const raw = window.localStorage.getItem(STORAGE_KEY)
  return raw ? parseProgress(raw) : emptyProgress()
}

const writeProgress = (progress: TutorialProgress): void => {
  if (typeof window === 'undefined') return
  window.localStorage.setItem(STORAGE_KEY, JSON.stringify(progress))
}

export interface TutorialProgressApi {
  progress: TutorialProgress
  ready: boolean
  markComplete: (lessonId: string) => void
  saveEditorState: (lessonId: string, files: Record<string, string>, solved: boolean) => void
  clearEditorState: (lessonId: string) => void
  setLastLesson: (lessonId: string) => void
}

export function useTutorialProgress(): TutorialProgressApi {
  const [progress, setProgress] = useState<TutorialProgress>(emptyProgress)
  const [ready, setReady] = useState(false)

  useEffect(() => {
    setProgress(readProgress())
    setReady(true)
  }, [])

  const update = useCallback((next: (current: TutorialProgress) => TutorialProgress) => {
    setProgress((current) => {
      const updated = next(current)
      writeProgress(updated)
      return updated
    })
  }, [])

  const markComplete = useCallback(
    (lessonId: string) => {
      update((current) =>
        current.completed.includes(lessonId) ? current : {...current, completed: [...current.completed, lessonId]},
      )
    },
    [update],
  )

  const saveEditorState = useCallback(
    (lessonId: string, files: Record<string, string>, solved: boolean) => {
      update((current) => ({
        ...current,
        editorState: {...current.editorState, [lessonId]: files},
        solved: {...current.solved, [lessonId]: solved},
      }))
    },
    [update],
  )

  const clearEditorState = useCallback(
    (lessonId: string) => {
      update((current) => {
        if (!(lessonId in current.editorState) && !(lessonId in current.solved)) return current
        const editorState = {...current.editorState}
        delete editorState[lessonId]
        const solved = {...current.solved}
        delete solved[lessonId]
        return {...current, editorState, solved}
      })
    },
    [update],
  )

  const setLastLesson = useCallback(
    (lessonId: string) => {
      update((current) => (current.lastLesson === lessonId ? current : {...current, lastLesson: lessonId}))
    },
    [update],
  )

  return {progress, ready, markComplete, saveEditorState, clearEditorState, setLastLesson}
}

export function firstIncompleteLesson(orderedIds: string[], completed: string[]): string {
  const completedSet = new Set(completed)
  return orderedIds.find((id) => !completedSet.has(id)) ?? orderedIds[0] ?? ''
}

export function readCompleted(): string[] {
  return readProgress().completed
}
