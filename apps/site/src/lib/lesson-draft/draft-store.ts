import type {CheckResult, TutorialCheck} from '@napl-lang/editor'
import type {PlayedEntry} from '../state-codecs/draft-codec'
import type {SessionStoreSlice} from '../session-store'

export interface LessonDraftConfig {
  readonly defaults: Readonly<Record<string, string>>
  readonly defaultActiveFile: string
  readonly promptName: string
  readonly completeOnVisit: boolean
  readonly solution: Readonly<Record<string, string>>
  readonly checks: readonly TutorialCheck[]
}

export interface LessonDraftState {
  readonly files: Readonly<Record<string, string>>
  readonly activeFile: string
  readonly solved: boolean
  readonly baseline: Readonly<Record<string, string>> | null
  readonly results: readonly CheckResult[]
  readonly replay?: readonly PlayedEntry[]
}

export interface SeedInput {
  readonly config: LessonDraftConfig
  readonly files: Readonly<Record<string, string>>
  readonly activeFile: string
  readonly solved: boolean
  readonly replay?: readonly PlayedEntry[]
}

export interface ReseedInput {
  readonly files: Readonly<Record<string, string>>
  readonly activeFile: string
  readonly replay?: readonly PlayedEntry[]
}

export interface TutorialDraftStore extends SessionStoreSlice {
  subscribe(listener: () => void): () => void
  getServerSnapshot(): undefined
  getSnapshot(lessonId: string): LessonDraftState | undefined
  getConfig(lessonId: string): LessonDraftConfig | undefined
  hasLesson(lessonId: string): boolean
  seed(lessonId: string, input: SeedInput): LessonDraftState
  applySeed(lessonId: string, input: ReseedInput): void
  setFile(lessonId: string, name: string, content: string): void
  setActiveFile(lessonId: string, name: string): void
  setReplay(lessonId: string, played: readonly PlayedEntry[]): void
  setSolved(lessonId: string, baseline: Readonly<Record<string, string>>): void
  setResults(lessonId: string, results: readonly CheckResult[]): void
  reset(lessonId: string): void
}

const frozenRecord = (record: Readonly<Record<string, string>>): Readonly<Record<string, string>> =>
  Object.freeze({...record})

export function createTutorialDraftStore(): TutorialDraftStore {
  const configs = new Map<string, LessonDraftConfig>()
  const states = new Map<string, LessonDraftState>()
  const listeners = new Set<() => void>()

  const notify = (): void => {
    for (const listener of listeners) listener()
  }

  const write = (lessonId: string, state: LessonDraftState): void => {
    states.set(lessonId, Object.freeze(state))
    notify()
  }

  const subscribe = (listener: () => void): (() => void) => {
    listeners.add(listener)
    return () => {
      listeners.delete(listener)
    }
  }

  const getServerSnapshot = (): undefined => undefined

  const getSnapshot = (lessonId: string): LessonDraftState | undefined => states.get(lessonId)

  const getConfig = (lessonId: string): LessonDraftConfig | undefined => configs.get(lessonId)

  const hasLesson = (lessonId: string): boolean => states.has(lessonId)

  const seed = (lessonId: string, input: SeedInput): LessonDraftState => {
    const existing = states.get(lessonId)
    if (existing) return existing
    configs.set(lessonId, input.config)
    const state: LessonDraftState = Object.freeze({
      files: frozenRecord(input.files),
      activeFile: input.activeFile,
      solved: input.solved,
      baseline: input.solved ? frozenRecord(input.config.solution) : null,
      results: [],
      replay: input.replay ? Object.freeze([...input.replay]) : undefined,
    })
    states.set(lessonId, state)
    return state
  }

  const applySeed = (lessonId: string, input: ReseedInput): void => {
    const current = states.get(lessonId)
    if (!current) return
    write(lessonId, {
      ...current,
      files: frozenRecord(input.files),
      activeFile: input.activeFile,
      replay: input.replay ? Object.freeze([...input.replay]) : undefined,
    })
  }

  const setFile = (lessonId: string, name: string, content: string): void => {
    const current = states.get(lessonId)
    if (!current) return
    if (current.files[name] === content) return
    write(lessonId, {...current, files: frozenRecord({...current.files, [name]: content})})
  }

  const setActiveFile = (lessonId: string, name: string): void => {
    const current = states.get(lessonId)
    if (!current || current.activeFile === name) return
    write(lessonId, {...current, activeFile: name})
  }

  const setReplay = (lessonId: string, played: readonly PlayedEntry[]): void => {
    const current = states.get(lessonId)
    if (!current) return
    write(lessonId, {...current, replay: Object.freeze([...played])})
  }

  const setSolved = (lessonId: string, baseline: Readonly<Record<string, string>>): void => {
    const current = states.get(lessonId)
    if (!current) return
    write(lessonId, {
      ...current,
      files: frozenRecord({...current.files, ...baseline}),
      solved: true,
      baseline: frozenRecord(baseline),
    })
  }

  const setResults = (lessonId: string, results: readonly CheckResult[]): void => {
    const current = states.get(lessonId)
    if (!current) return
    write(lessonId, {...current, results: Object.freeze([...results])})
  }

  const reset = (lessonId: string): void => {
    const current = states.get(lessonId)
    const config = configs.get(lessonId)
    if (!current || !config) return
    write(lessonId, {
      files: frozenRecord(config.defaults),
      activeFile: config.defaultActiveFile,
      solved: false,
      baseline: null,
      results: current.results,
    })
  }

  const dispose = (): void => {
    listeners.clear()
    configs.clear()
    states.clear()
  }

  return {
    subscribe,
    getServerSnapshot,
    getSnapshot,
    getConfig,
    hasLesson,
    seed,
    applySeed,
    setFile,
    setActiveFile,
    setReplay,
    setSolved,
    setResults,
    reset,
    dispose,
  }
}
