import type {ReactElement} from 'react'
import type {CheckResult} from '@napl-lang/editor'
import {Check, CircleDashed, Sparkles} from 'lucide-react'
import {cn} from '@/lib/utils'

export interface ObjectiveBarProps {
  objective: string
  results: CheckResult[]
  complete: boolean
  readingLesson: boolean
}

export function ObjectiveBar({objective, results, complete, readingLesson}: ObjectiveBarProps): ReactElement {
  return (
    <div
      className={cn(
        'rounded-lg border px-4 py-3 transition-colors',
        complete ? 'border-emerald-500/50 bg-emerald-500/10' : 'border-fd-border bg-fd-card',
      )}
    >
      <div className="flex items-center gap-2">
        {complete ? (
          <Sparkles className="size-4 text-emerald-500" aria-hidden />
        ) : (
          <span className="text-[10px] font-semibold uppercase tracking-widest text-fd-muted-foreground">
            Objective
          </span>
        )}
        <p className={cn('text-sm font-medium', complete ? 'text-emerald-600 dark:text-emerald-400' : '')}>
          {complete ? 'Lesson complete' : objective}
        </p>
      </div>
      {results.length > 0 ? (
        <ul className="mt-2.5 flex flex-col gap-1.5">
          {results.map((result) => (
            <li key={result.id} className="flex items-center gap-2 text-sm">
              {result.pass ? (
                <Check className="size-4 text-emerald-500" aria-hidden />
              ) : (
                <CircleDashed className="size-4 text-fd-muted-foreground" aria-hidden />
              )}
              <span className={result.pass ? 'text-fd-foreground' : 'text-fd-muted-foreground'}>{result.label}</span>
            </li>
          ))}
        </ul>
      ) : readingLesson ? (
        <p className="mt-1.5 text-sm text-fd-muted-foreground">
          Read through, then move on. This one completes on its own.
        </p>
      ) : null}
    </div>
  )
}
