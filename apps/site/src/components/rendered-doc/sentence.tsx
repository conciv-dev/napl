import {Fragment, type ReactElement} from 'react'
import type {SentenceRange} from '@/lib/rendered-doc/ast-types'
import type {AttributionSlice} from '@/lib/rendered-doc/layer-inputs'
import {attributionForRange, sliceLabel, toBodyRange} from '@/lib/rendered-doc/joins'
import {PreviewCard, PreviewCardContent, PreviewCardTrigger} from '@/components/ui/preview-card'
import {Spans} from './spans'

export function groupSentences(sentences: SentenceRange[]): SentenceRange[][] {
  const groups: SentenceRange[][] = []
  for (const sentence of sentences) {
    const current = groups[groups.length - 1]
    const last = current ? current[current.length - 1] : undefined
    if (current && last && sentence.line_start <= last.line_end) {
      current.push(sentence)
    } else {
      groups.push([sentence])
    }
  }
  return groups
}

export interface SentencesProps {
  sentences: SentenceRange[]
  attribution: AttributionSlice[] | null
  offset: number
  active: boolean
}

export function Sentences({sentences, attribution, offset, active}: SentencesProps): ReactElement {
  const groups = groupSentences(sentences)
  return (
    <>
      {groups.map((group, index) => (
        <Fragment key={index}>
          {index > 0 ? ' ' : ''}
          <SentenceGroup group={group} attribution={attribution} offset={offset} active={active} />
        </Fragment>
      ))}
    </>
  )
}

interface SentenceGroupProps {
  group: SentenceRange[]
  attribution: AttributionSlice[] | null
  offset: number
  active: boolean
}

function GroupText({group}: {group: SentenceRange[]}): ReactElement {
  return (
    <>
      {group.map((sentence, index) => (
        <Fragment key={index}>
          {index > 0 ? ' ' : ''}
          <Spans spans={sentence.spans} />
        </Fragment>
      ))}
    </>
  )
}

function SentenceGroup({group, attribution, offset, active}: SentenceGroupProps): ReactElement {
  const lineStart = Math.min(...group.map((sentence) => sentence.line_start))
  const lineEnd = Math.max(...group.map((sentence) => sentence.line_end))
  const slices = active
    ? attributionForRange(
        attribution,
        toBodyRange({line_start: lineStart, line_end: lineEnd, byte_start: 0, byte_end: 0}, offset),
      )
    : []

  if (!active || slices.length === 0) {
    return (
      <span>
        <GroupText group={group} />
      </span>
    )
  }

  return (
    <PreviewCard>
      <PreviewCardTrigger
        render={
          <span className="cursor-help rounded-sm underline decoration-fd-primary/40 decoration-dotted underline-offset-4 transition-colors hover:bg-fd-primary/10 data-popup-open:bg-fd-primary/10" />
        }
      >
        <GroupText group={group} />
      </PreviewCardTrigger>
      <PreviewCardContent>
        <div className="mb-1.5 text-xs font-medium uppercase tracking-wide text-fd-muted-foreground">
          Generated regions
        </div>
        <ul className="flex flex-col gap-1.5">
          {slices.map((slice, index) => (
            <li key={index} className="text-sm">
              <span className="font-mono text-xs text-fd-primary">{sliceLabel(slice)}</span>
              {slice.note ? <span className="block text-fd-muted-foreground">{slice.note}</span> : null}
            </li>
          ))}
        </ul>
      </PreviewCardContent>
    </PreviewCard>
  )
}
