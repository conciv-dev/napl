import {useState, type ReactElement} from 'react'
import {Dialog, VisuallyHidden} from 'radix-ui'
import {ListChecks, X} from 'lucide-react'
import {tutorialLessons} from '@/lib/tutorial-index.gen'
import {TutorialRail} from './tutorial-rail'

export interface TutorialNavSheetProps {
  currentId: string
  completed: string[]
}

export function TutorialNavSheet({currentId, completed}: TutorialNavSheetProps): ReactElement {
  const [open, setOpen] = useState(false)
  const current = tutorialLessons.find((lesson) => lesson.id === currentId)
  const completedCount = new Set(completed).size

  return (
    <Dialog.Root open={open} onOpenChange={setOpen}>
      <Dialog.Trigger className="flex w-full items-center justify-between gap-3 rounded-lg border border-fd-border bg-fd-card px-4 py-2.5 text-left text-sm">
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
      </Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-40 bg-black/50" />
        <Dialog.Content className="fixed inset-y-0 left-0 z-50 flex w-80 max-w-[85vw] flex-col gap-4 overflow-y-auto border-r border-fd-border bg-fd-background p-5 shadow-xl">
          <div className="flex items-center justify-between">
            <Dialog.Title className="text-[11px] font-semibold uppercase tracking-widest text-fd-muted-foreground">
              Lessons
            </Dialog.Title>
            <Dialog.Close
              className="rounded-md p-1 text-fd-muted-foreground hover:text-fd-foreground"
              aria-label="Close"
            >
              <X className="size-4" />
            </Dialog.Close>
          </div>
          <VisuallyHidden.Root asChild>
            <Dialog.Description>Jump to any lesson and see your completion.</Dialog.Description>
          </VisuallyHidden.Root>
          <TutorialRail currentId={currentId} completed={completed} onNavigate={() => setOpen(false)} />
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  )
}
