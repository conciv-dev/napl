import type {ReactElement} from 'react'
import {DynamicCodeBlock} from 'fumadocs-ui/components/dynamic-codeblock'

export interface ReferenceExampleProps {
  body: string
  name?: string
}

const isCliInvocation = (body: string): boolean => body.trim().startsWith('napl ') || body.trim().startsWith('napl\n')

export function ReferenceExample({body, name}: ReferenceExampleProps): ReactElement {
  const code = body.replace(/\n$/, '')
  const block = isCliInvocation(code) ? (
    <DynamicCodeBlock
      lang="bash"
      code={code
        .split('\n')
        .map((line) => `$ ${line}`)
        .join('\n')}
      codeblock={{className: 'my-0'}}
    />
  ) : (
    <DynamicCodeBlock lang="yaml" code={code} codeblock={{className: 'my-0'}} />
  )

  if (!name) return <div className="my-4">{block}</div>

  return (
    <div className="my-4">
      <p className="mb-2 text-sm font-medium text-[var(--fd-foreground)]">{name}</p>
      {block}
    </div>
  )
}
