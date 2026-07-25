import type {ReplayFixture, TutorialCheck} from '@napl-lang/editor'

export interface TutorialLessonFile {
  name: string
  language: 'napl' | 'source' | 'mapl'
  content: string
}

export interface TutorialLessonData {
  id: string
  dir: string
  slug: string[]
  part: number
  partTitle: string
  order: number
  title: string
  objective: string
  engine: 'none' | 'replay' | 'live'
  checks: TutorialCheck[]
  completeOnVisit: boolean
  files: TutorialLessonFile[]
  solution: Record<string, string>
  notes: string | null
  replay: {fixture: ReplayFixture} | null
}

const lessonFiles = import.meta.glob<{default: TutorialLessonData}>('../fixtures/tutorial/*.json')

export async function loadTutorialLesson(id: string): Promise<TutorialLessonData> {
  const load = lessonFiles[`../fixtures/tutorial/${id}.json`]
  if (!load) {
    throw new Error(`unknown tutorial lesson: ${id}`)
  }
  return (await load()).default
}

export function promptFileName(files: TutorialLessonFile[]): string {
  return files.find((file) => file.language === 'napl')?.name ?? files[0]?.name ?? ''
}
