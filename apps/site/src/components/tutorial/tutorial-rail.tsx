import type {ReactElement} from 'react'
import {Link} from '@tanstack/react-router'
import {Check} from 'lucide-react'
import type {TutorialLessonMeta, TutorialPart} from '@/server/tutorial-content'
import type {TutorialLessonLinkProps} from '@/lib/lesson-draft/controller-types'
import {cn} from '@/lib/utils'

export interface TutorialRailProps {
  currentId: string
  completed: string[]
  linkProps: (lessonId: string) => TutorialLessonLinkProps
  lessons: TutorialLessonMeta[]
  parts: TutorialPart[]
  onNavigate?: () => void
}

export function TutorialRail({
  currentId,
  completed,
  linkProps,
  lessons: tutorialLessons,
  parts: tutorialParts,
  onNavigate,
}: TutorialRailProps): ReactElement {
  const byId = new Map(tutorialLessons.map((lesson) => [lesson.id, lesson]))
  const completedSet = new Set(completed)

  return (
    <nav aria-label="Lessons" className="flex flex-col gap-6">
      {tutorialParts.map((part) => (
        <div key={part.part} className="flex flex-col gap-2">
          <div className="px-2 text-[11px] font-semibold uppercase tracking-widest text-fd-muted-foreground">
            Part {part.part} · {part.title}
          </div>
          <ul className="flex flex-col gap-0.5">
            {part.lessonIds.map((id) => {
              const lesson = byId.get(id)
              if (!lesson) return null
              const done = completedSet.has(id)
              const active = id === currentId
              return (
                <li key={id}>
                  <Link
                    {...linkProps(id)}
                    aria-current={active ? 'page' : undefined}
                    onClick={onNavigate}
                    className={cn(
                      'flex items-center gap-2.5 rounded-md px-2 py-1.5 text-sm transition-colors',
                      active
                        ? 'bg-fd-primary/10 font-medium text-fd-foreground'
                        : 'text-fd-muted-foreground hover:bg-fd-accent/50 hover:text-fd-foreground',
                    )}
                  >
                    <span
                      className={cn(
                        'flex size-4 shrink-0 items-center justify-center rounded-full border text-[10px]',
                        done
                          ? 'border-emerald-500 bg-emerald-500 text-white'
                          : active
                            ? 'border-fd-primary'
                            : 'border-fd-border',
                      )}
                      aria-hidden
                    >
                      {done ? <Check className="size-2.5" /> : null}
                    </span>
                    <span className="truncate">{lesson.title}</span>
                    {done ? <span className="sr-only">completed</span> : null}
                  </Link>
                </li>
              )
            })}
          </ul>
        </div>
      ))}
    </nav>
  )
}
