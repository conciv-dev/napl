import {createFileRoute, Link, notFound, useRouter, useRouterState} from '@tanstack/react-router'
import {createServerFn} from '@tanstack/react-start'
import {useQuery} from '@tanstack/react-query'
import {useDebouncedCallback, useDebouncer, type ReactDebouncer} from '@tanstack/react-pacer'
import {Suspense, useCallback, useEffect, useMemo} from 'react'
import {useStore} from 'zustand'
import {allPass} from '@napl-lang/editor'
import {ArrowLeft, ArrowRight} from 'lucide-react'
import {HomeLayout} from 'fumadocs-ui/layouts/home'
import {useFumadocsLoader} from 'fumadocs-core/source/client'
import browserCollections from 'collections/browser'
import {baseOptions} from '@/lib/layout.shared'
import {useMDXComponents} from '@/components/mdx'
import {tutorialSource} from '@/lib/tutorial-source'
import {tutorialRouteMetadataSchema} from '@/lib/tutorial-schema'
import {lessonById, tutorialLessons} from '@/lib/tutorial-index.gen'
import {ensureNaplWasm} from '@/lib/napl-wasm.browser'
import {loadTutorialLesson, promptFileName, type TutorialLessonData} from '@/lib/tutorial'
import {getTutorialDraftStore} from '@/lib/lesson-draft/get-draft-store'
import {progressRegistry} from '@/lib/state-codecs/progress-registry'
import {decodeProgress} from '@/lib/state-codecs/p-codec'
import type {PlayedEntry} from '@/lib/state-codecs/draft-codec'
import {
  commitDraftWrite,
  completionEdge,
  decodeSeed,
  draftExceedsUrlLimit,
  resetSolveEdge,
  solveEdge,
  storeFragment,
} from '@/lib/lesson-draft/controller-core'
import type {LessonDraftController, TutorialLessonLinkProps} from '@/lib/lesson-draft/controller-types'
import {computeCheckResults} from '@/lib/lesson-draft/checks'
import type {TutorialDraftStore} from '@/lib/lesson-draft/draft-store'
import {TutorialRail} from '@/components/tutorial/tutorial-rail'
import {TutorialNavSheet} from '@/components/tutorial/tutorial-nav-sheet'
import {TutorialPlayground} from '@/components/tutorial/tutorial-playground'
import type {TutorialStaticData} from '@/components/tutorial/tutorial-playground-static'

export const Route = createFileRoute('/tutorial/$lessonId')({
  validateSearch: (search: Record<string, unknown>): {p?: string} => ({
    p: typeof search.p === 'string' ? search.p : undefined,
  }),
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
    const metadata = tutorialRouteMetadataSchema.parse({
      id: page.data.id,
      part: page.data.part,
      partTitle: page.data.partTitle,
      order: page.data.order,
      title: page.data.title,
      objective: page.data.objective,
      engine: page.data.engine,
      completeOnVisit: page.data.checks.length === 0,
    })
    if (
      metadata.id !== lesson.id ||
      metadata.part !== lesson.part ||
      metadata.partTitle !== lesson.partTitle ||
      metadata.order !== lesson.order ||
      metadata.title !== lesson.title ||
      metadata.objective !== lesson.objective ||
      metadata.engine !== lesson.engine ||
      metadata.completeOnVisit !== lesson.completeOnVisit
    ) {
      throw new Error(
        `tutorial drift for "${lessonId}": lesson.mdx frontmatter and the generated catalog disagree. ` +
          `Run node --experimental-strip-types scripts/build-tutorial.ts from apps/site.`,
      )
    }
    const fixture = await loadTutorialLesson(lessonId)
    const staticData: TutorialStaticData = {
      title: promptFileName(fixture.files),
      files: fixture.files.map((file) => ({name: file.name, language: file.language, content: file.content})),
    }
    return {metadata, path: page.path, staticData}
  })

const clientLoader = browserCollections.tutorial.createClientLoader({
  component({default: MDX}) {
    return <MDX components={useMDXComponents()} />
  },
})

const isClient = typeof document !== 'undefined'

const fileRecordFrom = (lesson: TutorialLessonData): Record<string, string> => {
  const record: Record<string, string> = {}
  for (const file of lesson.files) record[file.name] = file.content
  return record
}

const lessonFromPathname = (pathname: string): string => {
  const segments = pathname.split('/').filter((segment) => segment.length > 0)
  return segments[segments.length - 1] ?? ''
}

const currentUrlBase = (): string => window.location.href.split('#')[0] ?? window.location.href

const NAVIGATE_BASE = {replace: true, resetScroll: false, hashScrollIntoView: false} as const

const EMPTY_FILES: Readonly<Record<string, string>> = Object.freeze({})
const EMPTY_RESULTS = Object.freeze([]) as LessonDraftController['results']

type RouterHandle = ReturnType<typeof useRouter>
type NavigateHandle = ReturnType<typeof Route.useNavigate>

function useDebouncedDraft(
  store: TutorialDraftStore,
  router: RouterHandle,
  navigate: NavigateHandle,
): ReactDebouncer<(capturedLessonId: string) => void> {
  return useDebouncer(
    (capturedLessonId: string) => {
      const currentLessonId = lessonFromPathname(router.state.location.pathname)
      const hash = storeFragment(store, capturedLessonId)
      if (draftExceedsUrlLimit(currentUrlBase(), hash)) return
      commitDraftWrite({capturedLessonId, currentLessonId, hash}, (nextHash) => {
        void navigate({
          ...NAVIGATE_BASE,
          to: '/tutorial/$lessonId',
          params: {lessonId: capturedLessonId},
          hash: nextHash,
          search: (prev: {p?: string}) => prev,
        })
      })
    },
    {wait: 400},
  )
}

function useRunCheck(store: TutorialDraftStore, router: RouterHandle, navigate: NavigateHandle, wasmReady: boolean) {
  return useDebouncedCallback(
    (capturedLessonId: string) => {
      const currentLessonId = lessonFromPathname(router.state.location.pathname)
      if (capturedLessonId !== currentLessonId) return
      const state = store.getSnapshot(capturedLessonId)
      const config = store.getConfig(capturedLessonId)
      if (!state || !config) return
      const results = computeCheckResults({
        files: state.files,
        checks: config.checks,
        promptName: config.promptName,
        solution: config.solution,
        solved: state.solved,
        wasmReady,
      })
      store.setResults(capturedLessonId, results)
      const complete = config.completeOnVisit || (results.length > 0 && allPass(results))
      if (!complete) return
      const search = router.state.location.search as {p?: string}
      const edge = completionEdge(decodeProgress(search.p ?? '', progressRegistry), capturedLessonId, progressRegistry)
      if (edge.changed) {
        void navigate({...NAVIGATE_BASE, search: (prev: {p?: string}) => ({...prev, p: edge.param})})
      }
    },
    {wait: 300},
  )
}

function useLessonDraftController(lessonId: string, completeOnVisit: boolean): LessonDraftController {
  const {sessionStore} = Route.useRouteContext()
  const store = getTutorialDraftStore(sessionStore)
  const router = useRouter()
  const navigate = Route.useNavigate()

  const wasmQuery = useQuery({
    queryKey: ['napl-wasm'],
    queryFn: async () => {
      await ensureNaplWasm()
      return true
    },
    enabled: isClient,
    staleTime: Number.POSITIVE_INFINITY,
  })
  const wasmReady = wasmQuery.data === true

  const fixtureQuery = useQuery({
    queryKey: ['tutorial-fixture', lessonId],
    queryFn: () => loadTutorialLesson(lessonId),
    enabled: isClient,
    staleTime: Number.POSITIVE_INFINITY,
  })
  const lesson = fixtureQuery.data

  const draftState = useStore(
    store,
    useCallback((state) => state.lessons.get(lessonId), [lessonId]),
  )

  const currentProgress = useCallback(() => {
    const search = router.state.location.search as {p?: string}
    return decodeProgress(search.p ?? '', progressRegistry)
  }, [router])

  const emitProgress = useCallback(
    (param: string) => {
      void navigate({...NAVIGATE_BASE, search: (prev: {p?: string}) => ({...prev, p: param})})
    },
    [navigate],
  )

  const writeDraft = useDebouncedDraft(store, router, navigate)
  const runCheck = useRunCheck(store, router, navigate, wasmReady)

  const locationHash = useRouterState({select: (state) => state.location.hash})

  useEffect(() => {
    if (!lesson) return
    const defaults = fileRecordFrom(lesson)
    const defaultActiveFile = promptFileName(lesson.files)
    const allowedFiles = lesson.files.map((file) => file.name)
    const rawHash = locationHash
    const decoded = decodeSeed({hash: rawHash, lessonId, allowedFiles})

    if (!store.hasLesson(lessonId)) {
      const progress = currentProgress()
      const solved = progress.solved.has(lessonId)
      const solvedDefaults = solved ? {...defaults, ...lesson.solution} : defaults
      store.seed(lessonId, {
        config: {
          defaults,
          defaultActiveFile,
          promptName: defaultActiveFile,
          completeOnVisit,
          solution: lesson.solution,
          checks: lesson.checks,
        },
        files: decoded ? {...defaults, ...decoded.files} : solvedDefaults,
        activeFile: decoded?.activeFile ?? defaultActiveFile,
        solved,
        replay: decoded?.replay?.played,
      })

      const canonical = storeFragment(store, lessonId)
      if (canonical !== rawHash) {
        void navigate({...NAVIGATE_BASE, hash: canonical, search: (prev: {p?: string}) => prev})
      }

      if (completeOnVisit) {
        const edge = completionEdge(progress, lessonId, progressRegistry)
        if (edge.changed) emitProgress(edge.param)
      }

      runCheck(lessonId)
      return
    }

    const canonical = storeFragment(store, lessonId)
    if (rawHash === canonical) {
      if (wasmReady) runCheck(lessonId)
      return
    }

    if (rawHash === '') {
      writeDraft.cancel()
      store.applySeed(lessonId, {files: defaults, activeFile: defaultActiveFile, replay: undefined})
      runCheck(lessonId)
      return
    }

    if (decoded) {
      writeDraft.cancel()
      store.applySeed(lessonId, {
        files: {...defaults, ...decoded.files},
        activeFile: decoded.activeFile ?? defaultActiveFile,
        replay: decoded.replay?.played,
      })
      runCheck(lessonId)
      return
    }

    void navigate({...NAVIGATE_BASE, hash: canonical, search: (prev: {p?: string}) => prev})
  }, [
    lessonId,
    lesson,
    completeOnVisit,
    store,
    navigate,
    locationHash,
    currentProgress,
    emitProgress,
    runCheck,
    writeDraft,
    wasmReady,
  ])

  const setFile = useCallback(
    (name: string, content: string) => {
      store.setFile(lessonId, name, content)
      writeDraft.maybeExecute(lessonId)
      runCheck(lessonId)
    },
    [store, lessonId, writeDraft, runCheck],
  )

  const setActiveFile = useCallback(
    (name: string) => {
      store.setActiveFile(lessonId, name)
      writeDraft.maybeExecute(lessonId)
    },
    [store, lessonId, writeDraft],
  )

  const setReplay = useCallback(
    (played: readonly PlayedEntry[]) => {
      store.setReplay(lessonId, played)
      writeDraft.maybeExecute(lessonId)
    },
    [store, lessonId, writeDraft],
  )

  const solve = useCallback(() => {
    if (!lesson) return
    store.setSolved(lessonId, lesson.solution)
    writeDraft.maybeExecute(lessonId)
    runCheck(lessonId)
    const edge = solveEdge(currentProgress(), lessonId, progressRegistry)
    if (edge.changed) emitProgress(edge.param)
  }, [store, lessonId, lesson, writeDraft, runCheck, currentProgress, emitProgress])

  const reset = useCallback(() => {
    store.reset(lessonId)
    runCheck(lessonId)
    const edge = resetSolveEdge(currentProgress(), lessonId, progressRegistry)
    void navigate({...NAVIGATE_BASE, hash: '', search: (prev: {p?: string}) => ({...prev, p: edge.param})})
  }, [store, lessonId, runCheck, currentProgress, navigate])

  const results = draftState?.results ?? EMPTY_RESULTS
  const complete = useMemo(
    () => Boolean(lesson) && (completeOnVisit || (results.length > 0 && allPass([...results]))),
    [lesson, completeOnVisit, results],
  )

  const draftTooLarge =
    isClient && draftState !== undefined && draftExceedsUrlLimit(currentUrlBase(), storeFragment(store, lessonId))

  return {
    lesson,
    wasmReady,
    files: draftState?.files ?? EMPTY_FILES,
    activeFile: draftState?.activeFile ?? '',
    solved: draftState?.solved ?? false,
    results,
    complete,
    draftTooLarge,
    replay: draftState?.replay,
    setFile,
    setActiveFile,
    setReplay,
    solve,
    reset,
  }
}

function LessonPage() {
  const {metadata} = useFumadocsLoader(Route.useLoaderData())
  const {path, staticData} = Route.useLoaderData()
  const lesson = metadata
  const search = Route.useSearch()
  const {sessionStore} = Route.useRouteContext()
  const store = getTutorialDraftStore(sessionStore)

  const controller = useLessonDraftController(lesson.id, lesson.completeOnVisit)
  const progress = decodeProgress(search.p ?? '', progressRegistry)
  const completed = useMemo(() => [...progress.completed], [progress])

  const linkProps = useCallback(
    (toLessonId: string): TutorialLessonLinkProps => ({
      to: '/tutorial/$lessonId',
      params: {lessonId: toLessonId},
      search: {p: search.p},
      hash: storeFragment(store, toLessonId),
    }),
    [search.p, store],
  )

  const orderedIds = tutorialLessons.map((entry) => entry.id)
  const index = orderedIds.indexOf(lesson.id)
  const prevId = index > 0 ? orderedIds[index - 1] : undefined
  const nextId = index >= 0 && index < orderedIds.length - 1 ? orderedIds[index + 1] : undefined

  return (
    <HomeLayout {...baseOptions()}>
      <div className="mx-auto grid w-full max-w-[1400px] gap-8 px-4 py-8 lg:grid-cols-[210px_minmax(0,1fr)_minmax(0,520px)] lg:px-8">
        <aside className="hidden lg:block">
          <div className="sticky top-20">
            <TutorialRail currentId={lesson.id} completed={completed} linkProps={linkProps} />
          </div>
        </aside>

        <main className="min-w-0">
          <div className="mb-4 lg:hidden">
            <TutorialNavSheet currentId={lesson.id} completed={completed} linkProps={linkProps} />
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
                {...linkProps(prevId)}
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
                {...linkProps(nextId)}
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
              objective={lesson.objective}
              engine={lesson.engine}
              completeOnVisit={lesson.completeOnVisit}
              staticData={staticData}
              controller={controller}
            />
          </div>
        </aside>
      </div>
    </HomeLayout>
  )
}
