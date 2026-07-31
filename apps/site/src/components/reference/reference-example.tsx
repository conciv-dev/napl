import type {ReactElement} from 'react'
import {DynamicCodeBlock} from 'fumadocs-ui/components/dynamic-codeblock'

export interface ReferenceExampleProps {
  body: string
  name?: string
}

const isCliInvocation = (body: string): boolean => body.trim().startsWith('napl ') || body.trim().startsWith('napl\n')

export function ReferenceExample({body}: ReferenceExampleProps): ReactElement {
  const code = body.replace(/\n$/, '')
  if (isCliInvocation(code)) {
    const shellSource = code
      .split('\n')
      .map((line) => `$ ${line}`)
      .join('\n')
    return <DynamicCodeBlock lang="bash" code={shellSource} codeblock={{className: 'my-4'}} />
  }
  return <DynamicCodeBlock lang="yaml" code={code} codeblock={{className: 'my-4'}} />
}
