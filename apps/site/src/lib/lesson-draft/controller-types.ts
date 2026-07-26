import type {CheckResult} from '@napl-lang/editor'
import type {TutorialLessonData} from '../tutorial'
import type {PlayedEntry} from '../state-codecs/draft-codec'

export interface TutorialLessonLinkProps {
  to: '/tutorial/$lessonId'
  params: {lessonId: string}
  search: {p?: string}
  hash: string
}

export interface LessonDraftController {
  readonly lesson: TutorialLessonData | undefined
  readonly wasmReady: boolean
  readonly files: Readonly<Record<string, string>>
  readonly activeFile: string
  readonly solved: boolean
  readonly results: readonly CheckResult[]
  readonly complete: boolean
  readonly draftTooLarge: boolean
  readonly replay: readonly PlayedEntry[] | undefined
  setFile(name: string, content: string): void
  setActiveFile(name: string): void
  setReplay(played: readonly PlayedEntry[]): void
  solve(): void
  reset(): void
}
