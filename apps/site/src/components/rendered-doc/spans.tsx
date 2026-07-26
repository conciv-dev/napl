import type {ReactElement} from 'react'
import type {Span} from '@/lib/rendered-doc/ast-types'

export function Spans({spans}: {spans: Span[]}): ReactElement {
  return (
    <>
      {spans.map((span, index) => (
        <SpanNode key={index} span={span} />
      ))}
    </>
  )
}

function SpanNode({span}: {span: Span}): ReactElement {
  switch (span.kind) {
    case 'text':
      return <>{span.text}</>
    case 'inline_code':
      return (
        <code className="rounded bg-fd-muted px-1 py-0.5 font-mono text-[0.85em] text-fd-foreground">{span.text}</code>
      )
    case 'emphasis':
      return (
        <em className="italic">
          <Spans spans={span.spans} />
        </em>
      )
    case 'strong':
      return (
        <strong className="font-semibold text-fd-foreground">
          <Spans spans={span.spans} />
        </strong>
      )
  }
}
