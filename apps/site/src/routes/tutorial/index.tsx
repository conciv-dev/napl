import {createFileRoute, redirect} from '@tanstack/react-router'
import {createServerFn} from '@tanstack/react-start'
import type {ReactNode} from 'react'
import {HomeLayout} from 'fumadocs-ui/layouts/home'
import {baseOptions} from '@/lib/layout.shared'
import {decodeProgress} from '@/lib/state-codecs/p-codec'
import {progressRegistry} from '@/lib/state-codecs/progress-registry'

const indexLoader = createServerFn({method: 'GET'}).handler(async () => {
  const {loadTutorialIndex} = await import('@/server/tutorial-content')
  const index = loadTutorialIndex()
  return {lessonIds: index.lessons.map((lesson) => lesson.id), firstLessonId: index.firstLessonId}
})

export const Route = createFileRoute('/tutorial/')({
  validateSearch: (search: Record<string, unknown>): {p?: string} => ({
    p: typeof search.p === 'string' ? search.p : undefined,
  }),
  loaderDeps: ({search}) => ({p: search.p}),
  loader: async ({deps}) => {
    const {lessonIds, firstLessonId} = await indexLoader()
    const progress = decodeProgress(deps.p ?? '', progressRegistry)
    const target = lessonIds.find((id) => !progress.completed.has(id)) ?? firstLessonId
    throw redirect({
      to: '/tutorial/$lessonId',
      params: {lessonId: target},
      search: {p: deps.p},
      replace: true,
    })
  },
  component: TutorialIndex,
})

function TutorialIndex(): ReactNode {
  return (
    <HomeLayout {...baseOptions()}>
      <div className="mx-auto flex min-h-[40vh] w-full max-w-[1400px] items-center justify-center px-4 py-8">
        <p className="text-sm text-fd-muted-foreground">Opening your tutorial.</p>
      </div>
    </HomeLayout>
  )
}
