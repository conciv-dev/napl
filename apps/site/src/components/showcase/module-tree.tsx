import {useMemo, type ReactElement} from 'react'
import {Accordion} from '@base-ui/react/accordion'
import {ChevronRight, FileText, Folder} from 'lucide-react'
import {cn} from '@/lib/utils'
import {Button} from '@/components/ui/button'
import type {ShowcaseIndexEntry} from '@/lib/fixtures'

export interface ModuleTreeProps {
  entries: ShowcaseIndexEntry[]
  selected: string
  onSelect: (module: string) => void
}

const DIR_ORDER = ['schemas', 'core', 'cli', 'root']
const DIR_LABEL: Record<string, string> = {
  schemas: 'schemas',
  core: 'core',
  cli: 'cli',
  root: 'modules',
}

export function ModuleTree({entries, selected, onSelect}: ModuleTreeProps): ReactElement {
  const groups = useMemo(() => {
    const byDir = new Map<string, ShowcaseIndexEntry[]>()
    for (const entry of entries) {
      const dir = entry.dir || 'root'
      const bucket = byDir.get(dir) ?? []
      bucket.push(entry)
      byDir.set(dir, bucket)
    }
    return [...byDir.entries()]
      .toSorted((a, b) => {
        const ai = DIR_ORDER.indexOf(a[0])
        const bi = DIR_ORDER.indexOf(b[0])
        return (ai < 0 ? 99 : ai) - (bi < 0 ? 99 : bi)
      })
      .map(([dir, list]) => ({
        dir,
        list: [...list].toSorted((a, b) => a.module.localeCompare(b.module)),
      }))
  }, [entries])

  return (
    <Accordion.Root multiple defaultValue={groups.map((group) => group.dir)} className="flex flex-col gap-0.5">
      {groups.map((group) => (
        <Accordion.Item key={group.dir} value={group.dir} className="border-none">
          <Accordion.Header className="m-0">
            <Accordion.Trigger
              data-testid={`tree-folder-${group.dir}`}
              className="group/dir flex w-full items-center gap-1.5 rounded-md px-2 py-1.5 text-left text-xs font-medium text-fd-muted-foreground transition-colors outline-none hover:bg-fd-accent hover:text-fd-foreground focus-visible:ring-2 focus-visible:ring-fd-ring/60 max-sm:justify-center max-sm:gap-0 max-sm:px-1"
            >
              <ChevronRight className="size-3.5 shrink-0 transition-transform duration-200 group-aria-expanded/dir:rotate-90 max-sm:hidden" />
              <Folder className="size-3.5 shrink-0 text-fd-muted-foreground" />
              <span className="flex-1 max-sm:sr-only">{DIR_LABEL[group.dir] ?? group.dir}/</span>
              <span className="rounded-full bg-fd-secondary px-1.5 py-0.5 text-[10px] tabular-nums text-fd-muted-foreground max-sm:hidden">
                {group.list.length}
              </span>
            </Accordion.Trigger>
          </Accordion.Header>
          <Accordion.Panel className="overflow-hidden">
            <div className="ml-2 flex flex-col gap-0.5 border-l border-fd-border/70 pt-0.5 pl-1.5 max-sm:ml-0 max-sm:border-l-0 max-sm:pl-0">
              {group.list.map((entry) => {
                const active = entry.module === selected
                return (
                  <Button
                    key={entry.module}
                    type="button"
                    variant="ghost"
                    size="sm"
                    aria-label={entry.promptFile}
                    aria-current={active ? 'true' : undefined}
                    onClick={() => onSelect(entry.module)}
                    className={cn(
                      'h-auto w-full justify-start gap-1.5 px-2 py-1 text-[13px] font-normal text-fd-foreground/80 max-sm:justify-center max-sm:px-1',
                      active &&
                        'bg-fd-primary/10 font-medium text-fd-primary hover:bg-fd-primary/10 hover:text-fd-primary',
                    )}
                  >
                    <FileText
                      className={cn('size-3.5 shrink-0', active ? 'text-fd-primary' : 'text-fd-muted-foreground/70')}
                    />
                    <span className="truncate font-mono text-xs max-sm:hidden">{entry.promptFile}</span>
                  </Button>
                )
              })}
            </div>
          </Accordion.Panel>
        </Accordion.Item>
      ))}
    </Accordion.Root>
  )
}
