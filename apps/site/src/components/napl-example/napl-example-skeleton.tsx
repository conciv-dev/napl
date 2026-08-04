import '@napl-lang/editor/styles.css'
import {CHROME, DOT, DOT_AMBER, DOT_GREEN, DOT_RED, DOTS, EDITOR_PANE, PLAYGROUND} from '@napl-lang/editor'
import type {ReactElement} from 'react'
import {Skeleton} from '@/components/ui/skeleton'
import {PANE, PANE_DIVIDER, PANES, PANES_HOST, TAB_STRIP} from '@/components/playground/playground-classes'

const BAR = 'bg-[var(--napl-border)] motion-reduce:animate-none'

const PROMPT_LINES = ['w-[34%]', 'w-[72%]', 'w-[58%]', 'w-[66%]', 'w-[28%]', 'w-[70%]', 'w-[44%]', 'w-[61%]']

const GENERATED_LINES = ['w-[52%]', 'w-[36%]', 'w-[68%]', 'w-[45%]', 'w-[59%]']

const PROMPT_TABS = ['w-16', 'w-20']

const GENERATED_TABS = ['w-14', 'w-[68px]', 'w-[76px]']

function TabStripSkeleton({widths}: {widths: string[]}): ReactElement {
  return (
    <div className={TAB_STRIP} aria-hidden="true">
      {widths.map((width) => (
        <span key={width} className="inline-flex flex-none items-center gap-[7px] px-3.5 pt-2.5 pb-[11px]">
          <span className="flex h-[13px] items-center">
            <Skeleton className={`size-1.5 rounded-full ${BAR}`} />
          </span>
          <span className="flex h-[13px] items-center">
            <Skeleton className={`h-[9px] ${width} ${BAR}`} />
          </span>
        </span>
      ))}
    </div>
  )
}

function LinesSkeleton({widths, height}: {widths: string[]; height: string}): ReactElement {
  return (
    <div className={EDITOR_PANE}>
      <div className={`flex flex-col gap-[11px] px-4 py-3.5 ${height}`} aria-hidden="true">
        {widths.map((width) => (
          <Skeleton key={width} className={`h-[9px] ${width} ${BAR}`} />
        ))}
      </div>
    </div>
  )
}

export function NaplExampleSkeleton(): ReactElement {
  return (
    <div className={`${PLAYGROUND} dark`} data-napl-surface role="status" aria-label="Loading example">
      <div className={CHROME}>
        <div className={DOTS} aria-hidden="true">
          <span className={`${DOT} ${DOT_RED}`} />
          <span className={`${DOT} ${DOT_AMBER}`} />
          <span className={`${DOT} ${DOT_GREEN}`} />
        </div>
        <span className="flex h-7 items-center">
          <Skeleton className={`h-[11px] w-28 ${BAR}`} />
        </span>
      </div>
      <div className={PANES_HOST}>
        <div className={PANES}>
          <div className={PANE}>
            <TabStripSkeleton widths={PROMPT_TABS} />
            <LinesSkeleton widths={PROMPT_LINES} height="h-[440px]" />
          </div>
          <div className={`${PANE} ${PANE_DIVIDER}`}>
            <TabStripSkeleton widths={GENERATED_TABS} />
            <LinesSkeleton widths={GENERATED_LINES} height="h-[331px]" />
          </div>
        </div>
      </div>
    </div>
  )
}
