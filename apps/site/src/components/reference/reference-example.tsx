import type {ReactElement} from 'react'
import {DynamicCodeBlock} from 'fumadocs-ui/components/dynamic-codeblock'

export interface ReferenceExampleProps {
  body: string
  name?: string
}

const isCliInvocation = (body: string): boolean => body.trim().startsWith('napl ') || body.trim().startsWith('napl\n')

export function ReferenceExample({body, name}: ReferenceExampleProps): ReactElement {
  const code = body.replace(/\n$/, '')
  return isCliInvocation(code) ? (
    <DynamicCodeBlock
      lang="bash"
      code={code
        .split('\n')
        .map((line) => `$ ${line}`)
        .join('\n')}
      codeblock={{title: name}}
    />
  ) : (
    <DynamicCodeBlock lang="yaml" code={code} codeblock={{title: name}} />
  )
}
