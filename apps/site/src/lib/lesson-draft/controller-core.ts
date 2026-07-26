import {encodeProgress, type Progress, type ProgressInput} from '../state-codecs/p-codec'
import {
  encodeDraftFragment,
  parseDraftFragment,
  type DraftEnvelope,
  type PlayedEntry,
} from '../state-codecs/draft-codec'
import type {ProgressRegistry} from '../state-codecs/registry'
import type {TutorialDraftStore} from './draft-store'

export type DraftFiles = Readonly<Record<string, string>>

export function filesEqual(a: DraftFiles, b: DraftFiles): boolean {
  const aKeys = Object.keys(a)
  const bKeys = Object.keys(b)
  if (aKeys.length !== bKeys.length) return false
  for (const key of aKeys) {
    if (!Object.prototype.hasOwnProperty.call(b, key)) return false
    if (a[key] !== b[key]) return false
  }
  return true
}

export interface CanonicalInput {
  readonly lessonId: string
  readonly files: DraftFiles
  readonly defaults: DraftFiles
  readonly activeFile: string
  readonly defaultActiveFile: string
  readonly replay?: readonly PlayedEntry[]
}

export function canonicalFragment(input: CanonicalInput): string {
  const filesDiverge = !filesEqual(input.files, input.defaults)
  const activeDiverges = input.activeFile !== '' && input.activeFile !== input.defaultActiveFile
  const replay = input.replay
  const hasReplay = replay !== undefined && replay.length > 0
  if (!filesDiverge && !activeDiverges && !hasReplay) return ''
  const envelope: DraftEnvelope = {v: 1, lesson: input.lessonId, files: {...input.files}}
  if (activeDiverges) envelope.activeFile = input.activeFile
  if (replay !== undefined && replay.length > 0) envelope.replay = {played: [...replay]}
  return encodeDraftFragment(envelope)
}

export interface SeedDecodeInput {
  readonly hash: string
  readonly lessonId: string
  readonly allowedFiles: readonly string[]
}

export function decodeSeed(input: SeedDecodeInput): DraftEnvelope | null {
  return parseDraftFragment(input.hash, {lesson: input.lessonId, files: input.allowedFiles})
}

export interface DraftWriteRequest {
  readonly capturedLessonId: string
  readonly currentLessonId: string
  readonly hash: string
}

export function commitDraftWrite(request: DraftWriteRequest, navigate: (hash: string) => void): boolean {
  if (request.capturedLessonId !== request.currentLessonId) return false
  navigate(request.hash)
  return true
}

export const MAX_URL_LENGTH = 16384

export function draftUrlLength(baseUrl: string, hash: string): number {
  return hash === '' ? baseUrl.length : baseUrl.length + hash.length + 1
}

export function draftExceedsUrlLimit(baseUrl: string, hash: string): boolean {
  return draftUrlLength(baseUrl, hash) > MAX_URL_LENGTH
}

export interface ProgressEdge {
  readonly changed: boolean
  readonly param: string
}

const withMember = (set: ReadonlySet<string>, id: string): {changed: boolean; next: Set<string>} => {
  const next = new Set(set)
  if (next.has(id)) return {changed: false, next}
  next.add(id)
  return {changed: true, next}
}

const withoutMember = (set: ReadonlySet<string>, id: string): {changed: boolean; next: Set<string>} => {
  const next = new Set(set)
  if (!next.has(id)) return {changed: false, next}
  next.delete(id)
  return {changed: true, next}
}

const encode = (input: ProgressInput, registry: ProgressRegistry): string => encodeProgress(input, registry)

export function completionEdge(progress: Progress, lessonId: string, registry: ProgressRegistry): ProgressEdge {
  const completed = withMember(progress.completed, lessonId)
  const param = encode(
    {
      completed: completed.next,
      solved: progress.solved,
      completedCarry: progress.completedCarry,
      solvedCarry: progress.solvedCarry,
    },
    registry,
  )
  return {changed: completed.changed, param}
}

export function solveEdge(progress: Progress, lessonId: string, registry: ProgressRegistry): ProgressEdge {
  const solved = withMember(progress.solved, lessonId)
  const param = encode(
    {
      completed: progress.completed,
      solved: solved.next,
      completedCarry: progress.completedCarry,
      solvedCarry: progress.solvedCarry,
    },
    registry,
  )
  return {changed: solved.changed, param}
}

export function resetSolveEdge(progress: Progress, lessonId: string, registry: ProgressRegistry): ProgressEdge {
  const solved = withoutMember(progress.solved, lessonId)
  const param = encode(
    {
      completed: progress.completed,
      solved: solved.next,
      completedCarry: progress.completedCarry,
      solvedCarry: progress.solvedCarry,
    },
    registry,
  )
  return {changed: solved.changed, param}
}

export function editedSinceSolve(files: DraftFiles, solution: DraftFiles, solved: boolean): boolean {
  if (!solved) return true
  return !Object.entries(solution).every(([name, content]) => files[name] === content)
}

export function storeFragment(store: TutorialDraftStore, lessonId: string): string {
  const state = store.getSnapshot(lessonId)
  const config = store.getConfig(lessonId)
  if (!state || !config) return ''
  return canonicalFragment({
    lessonId,
    files: state.files,
    defaults: config.defaults,
    activeFile: state.activeFile,
    defaultActiveFile: config.defaultActiveFile,
    replay: state.replay,
  })
}
