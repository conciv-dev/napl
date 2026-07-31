import type {ReactElement} from 'react'
import {Callout} from 'fumadocs-ui/components/callout'
import type {ReferenceDocsPayload} from '@/lib/reference'
import {ReferenceMarkdown} from './reference-markdown'

export interface ReferencePayloadProps {
  payload: ReferenceDocsPayload
}

export function ReferencePayload({payload}: ReferencePayloadProps): ReactElement {
  if (payload.directive === 'docs') {
    return <ReferenceMarkdown body={payload.body} />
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
  return <ReferenceMarkdown body={payload.body} />
}
