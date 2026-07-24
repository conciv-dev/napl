import {createFileRoute, useNavigate} from '@tanstack/react-router'
import {useEffect, type ReactElement} from 'react'
import {HomeLayout} from 'fumadocs-ui/layouts/home'
import {baseOptions} from '@/lib/layout.shared'
import {firstLessonId, tutorialLessons} from '@/lib/tutorial-index.gen'
import {firstIncompleteLesson, readCompleted} from '@/lib/tutorial-progress'

export const Route = createFileRoute('/tutorial/')({
  component: TutorialIndex,
})

function TutorialIndex(): ReactElement {
  const navigate = useNavigate()

  useEffect(() => {
    const target =
      firstIncompleteLesson(
        tutorialLessons.map((lesson) => lesson.id),
        readCompleted(),
      ) || firstLessonId
    void navigate({to: '/tutorial/$lessonId', params: {lessonId: target}, replace: true})
  }, [navigate])

  return (
    <HomeLayout {...baseOptions()}>
      <div className="mx-auto flex min-h-[40vh] w-full max-w-[1400px] items-center justify-center px-4 py-8">
        <p className="text-sm text-fd-muted-foreground">Opening your tutorial.</p>
      </div>
    </HomeLayout>
  )
}
