import type {ReplayFixture, TutorialCheck} from '@napl-lang/editor'

export interface TutorialLessonFile {
  name: string
  language: 'napl' | 'source' | 'mapl'
  content: string
}

export interface TutorialLessonData {
  files: TutorialLessonFile[]
  checks: TutorialCheck[]
  solution: Record<string, string>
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
