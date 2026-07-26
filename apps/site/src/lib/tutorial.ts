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

export function promptFileName(files: TutorialLessonFile[]): string {
  return files.find((file) => file.language === 'napl')?.name ?? files[0]?.name ?? ''
}
