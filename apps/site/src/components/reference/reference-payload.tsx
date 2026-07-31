import type {ReactElement} from 'react'
import {Callout} from 'fumadocs-ui/components/callout'
import type {ReferenceDocsPayload} from '@/lib/reference'
import {ReferenceMarkdown} from './reference-markdown'
import {ReferenceExample} from './reference-example'

export interface ReferencePayloadProps {
  payload: ReferenceDocsPayload
}

export function ReferencePayload({payload}: ReferencePayloadProps): ReactElement {
  if (payload.directive === 'docs') {
    return <ReferenceMarkdown body={payload.body} />
  }
  if (payload.directive === 'example') {
    return <ReferenceExample body={payload.body} name={payload.attrs.name} />
  }
  if (payload.directive === 'note') {
    return (
      <Callout type="info">
        <ReferenceMarkdown body={payload.body} />
      </Callout>
    )
  }
  if (payload.directive === 'warning') {
    return (
      <Callout type="warn">
        <ReferenceMarkdown body={payload.body} />
      </Callout>
    )
  }
  return (
    <div className="my-4 rounded-[12px] border border-[var(--fd-border)] p-4">
      <div className="mb-2 text-[11px] font-medium uppercase tracking-wide text-[var(--fd-muted-foreground)]">
        {payload.directive}
      </div>
      <ReferenceMarkdown body={payload.body} />
    </div>
  )
}
