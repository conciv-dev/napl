import {createFileRoute, Link, notFound} from '@tanstack/react-router'
import {createServerFn} from '@tanstack/react-start'
import {Suspense, useEffect} from 'react'
import {ArrowLeft, ArrowRight} from 'lucide-react'
import {HomeLayout} from 'fumadocs-ui/layouts/home'
import {useFumadocsLoader} from 'fumadocs-core/source/client'
import browserCollections from 'collections/browser'
import {baseOptions} from '@/lib/layout.shared'
import {useMDXComponents} from '@/components/mdx'
import {tutorialSource} from '@/lib/tutorial-source'
import {lessonById, tutorialLessons} from '@/lib/tutorial-index.gen'
import {useTutorialProgress} from '@/lib/tutorial-progress'
import {TutorialRail} from '@/components/tutorial/tutorial-rail'
import {TutorialNavSheet} from '@/components/tutorial/tutorial-nav-sheet'
import {TutorialPlayground} from '@/components/tutorial/tutorial-playground'

export const Route = createFileRoute('/tutorial/$lessonId')({
  component: LessonPage,
  loader: async ({params}) => {
    const data = await serverLoader({data: params.lessonId})
    await clientLoader.preload(data.path)
    return data
  },
})

const serverLoader = createServerFn({method: 'GET'})
  .validator((lessonId: string) => lessonId)
  .handler(async ({data: lessonId}) => {
    const lesson = lessonById(lessonId)
    if (!lesson) throw notFound()
    const page = tutorialSource.getPage(lesson.slug)
    if (!page) throw notFound()
    return {lessonId, path: page.path}
  })

const clientLoader = browserCollections.tutorial.createClientLoader({
  component({default: MDX}) {
    return <MDX components={useMDXComponents()} />
  },
})

function LessonPage() {
  const {lessonId, path} = useFumadocsLoader(Route.useLoaderData())
  const lesson = lessonById(lessonId)
  const {progress, ready, markComplete, saveEditorState, clearEditorState, setLastLesson} = useTutorialProgress()

  useEffect(() => {
    if (lesson) setLastLesson(lesson.id)
  }, [lesson, setLastLesson])

  if (!lesson) return null

  const orderedIds = tutorialLessons.map((entry) => entry.id)
  const index = orderedIds.indexOf(lesson.id)
  const prevId = index > 0 ? orderedIds[index - 1] : undefined
  const nextId = index >= 0 && index < orderedIds.length - 1 ? orderedIds[index + 1] : undefined

  return (
    <HomeLayout {...baseOptions()}>
      <div className="mx-auto grid w-full max-w-[1400px] gap-8 px-4 py-8 lg:grid-cols-[210px_minmax(0,1fr)_minmax(0,520px)] lg:px-8">
        <aside className="hidden lg:block">
          <div className="sticky top-20">
            <TutorialRail currentId={lesson.id} completed={progress.completed} />
          </div>
        </aside>

        <main className="min-w-0">
          <div className="mb-4 lg:hidden">
            <TutorialNavSheet currentId={lesson.id} completed={progress.completed} />
          </div>
          <div className="mb-1 text-[11px] font-semibold uppercase tracking-widest text-fd-muted-foreground">
            Part {lesson.part} · {lesson.partTitle}
          </div>
          <h1 className="mb-4 text-2xl font-bold tracking-tight">{lesson.title}</h1>
          <article className="prose prose-sm max-w-none dark:prose-invert fd-prose">
            <Suspense fallback={<p className="text-fd-muted-foreground">Loading lesson…</p>}>
              {clientLoader.useContent(path)}
            </Suspense>
          </article>

          <nav className="mt-10 flex items-center justify-between border-t border-fd-border pt-5 text-sm">
            {prevId ? (
              <Link
                to="/tutorial/$lessonId"
                params={{lessonId: prevId}}
                className="inline-flex items-center gap-1.5 text-fd-muted-foreground hover:text-fd-foreground"
              >
                <ArrowLeft className="size-4" />
                {lessonById(prevId)?.title ?? 'Previous'}
              </Link>
            ) : (
              <span />
            )}
            {nextId ? (
              <Link
                to="/tutorial/$lessonId"
                params={{lessonId: nextId}}
                className="inline-flex items-center gap-1.5 font-medium text-fd-foreground hover:text-fd-primary"
              >
                {lessonById(nextId)?.title ?? 'Next'}
                <ArrowRight className="size-4" />
              </Link>
            ) : (
              <span />
            )}
          </nav>
        </main>

        <aside className="min-w-0">
          <div className="lg:sticky lg:top-20">
            <TutorialPlayground
              key={lesson.id}
              lessonId={lesson.id}
              objective={lesson.objective}
              completeOnVisit={lesson.completeOnVisit}
              savedFiles={progress.editorState[lesson.id]}
              savedSolved={progress.solved[lesson.id]}
              savedFilesReady={ready}
              onComplete={markComplete}
              onFilesChange={saveEditorState}
              onReset={clearEditorState}
            />
          </div>
        </aside>
      </div>
    </HomeLayout>
  )
}
