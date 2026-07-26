import type {ReactElement} from 'react'
import type {MaplRecord, MaplKind} from '@/lib/rendered-doc/layer-inputs'
import {Popover, PopoverContent, PopoverTrigger} from '@/components/ui/popover'

const KIND_LABEL: Record<MaplKind, string> = {
  note: 'Note',
  assumption: 'Assumption',
  ambiguity: 'Ambiguity',
  'no-op': 'No change needed',
}

const KIND_GLYPH: Record<MaplKind, string> = {
  note: 'N',
  assumption: 'A',
  ambiguity: '?',
  'no-op': '∅',
}

function markerClass(kind: MaplKind): string {
  if (kind === 'note') {
    return 'border-fd-primary/40 bg-fd-primary/10 text-fd-primary'
  }
  return 'border-amber-500/40 bg-amber-500/10 text-amber-700 dark:text-amber-300'
}

export function MaplMargin({records}: {records: MaplRecord[]}): ReactElement | null {
  if (records.length === 0) return null
  return (
    <div className="flex flex-row flex-wrap gap-1 pt-0.5 md:flex-col md:items-start">
      {records.map((record, index) => (
        <Popover key={index}>
          <PopoverTrigger
            render={
              <button
                type="button"
                aria-label={`${KIND_LABEL[record.kind]} from the machine layer, prompt lines ${record.promptLines[0]} to ${record.promptLines[1]}`}
                className={`flex size-6 items-center justify-center rounded-md border font-mono text-xs leading-none transition-transform hover:scale-105 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-fd-ring ${markerClass(record.kind)}`}
              />
            }
          >
            {KIND_GLYPH[record.kind]}
          </PopoverTrigger>
          <PopoverContent side="left" align="start">
            <div className="mb-1 flex items-baseline justify-between gap-2">
              <span className="text-xs font-medium uppercase tracking-wide text-fd-muted-foreground">
                {KIND_LABEL[record.kind]}
              </span>
              <span className="font-mono text-xs text-fd-muted-foreground">
                lines {record.promptLines[0]}–{record.promptLines[1]}
              </span>
            </div>
            <p className="text-sm text-fd-foreground">{record.text}</p>
          </PopoverContent>
        </Popover>
      ))}
    </div>
  )
}
