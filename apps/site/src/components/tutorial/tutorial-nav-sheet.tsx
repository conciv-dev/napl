import {useState, type ReactElement} from 'react'
import {ListChecks} from 'lucide-react'
import type {TutorialLessonMeta, TutorialPart} from '@/server/tutorial-content'
import type {TutorialLessonLinkProps} from '@/lib/lesson-draft/controller-types'
import {Sheet, SheetContent, SheetDescription, SheetTitle, SheetTrigger} from '@/components/ui/sheet'
import {TutorialRail} from './tutorial-rail'

export interface TutorialNavSheetProps {
  currentId: string
  completed: string[]
  linkProps: (lessonId: string) => TutorialLessonLinkProps
  lessons: TutorialLessonMeta[]
  parts: TutorialPart[]
}

export function TutorialNavSheet({
  currentId,
  completed,
  linkProps,
  lessons: tutorialLessons,
  parts,
}: TutorialNavSheetProps): ReactElement {
  const [open, setOpen] = useState(false)
  const current = tutorialLessons.find((lesson) => lesson.id === currentId)
  const completedCount = new Set(completed).size

  return (
    <Sheet open={open} onOpenChange={setOpen}>
      <SheetTrigger className="flex w-full items-center justify-between gap-3 rounded-lg border border-fd-border bg-fd-card px-4 py-2.5 text-left text-sm">
        <span className="flex items-center gap-2.5">
          <ListChecks className="size-4 text-fd-muted-foreground" aria-hidden />
          <span className="flex flex-col">
            <span className="text-[11px] font-semibold uppercase tracking-widest text-fd-muted-foreground">
              Lessons
            </span>
            <span className="font-medium text-fd-foreground">{current?.title ?? 'All lessons'}</span>
          </span>
        </span>
        <span className="text-xs text-fd-muted-foreground">
          {completedCount} of {tutorialLessons.length} done
        </span>
      </SheetTrigger>
      <SheetContent
        side="left"
        className="w-80 max-w-[85vw] gap-4 overflow-y-auto border-r border-fd-border bg-fd-background p-5 sm:max-w-[85vw]"
      >
        <SheetTitle className="text-[11px] font-semibold uppercase tracking-widest text-fd-muted-foreground">
          Lessons
        </SheetTitle>
        <SheetDescription className="sr-only">Jump to any lesson and see your completion.</SheetDescription>
        <TutorialRail
          currentId={currentId}
          completed={completed}
          linkProps={linkProps}
          lessons={tutorialLessons}
          parts={parts}
          onNavigate={() => setOpen(false)}
        />
      </SheetContent>
    </Sheet>
  )
}
