import type {ReactElement, ReactNode} from 'react'
import ReactMarkdown from 'react-markdown'
import remarkGfm from 'remark-gfm'
import defaultMdxComponents from 'fumadocs-ui/mdx'
import {DynamicCodeBlock} from 'fumadocs-ui/components/dynamic-codeblock'

export interface ReferenceMarkdownProps {
  body: string
}

const langFor = (className: string | undefined): string => {
  const match = /language-(\w+)/.exec(className ?? '')
  return match?.[1] ?? 'text'
}

function MarkdownCode({className, children}: {className?: string; children?: ReactNode}): ReactElement {
  if (!className) {
    return <code className={className}>{children}</code>
  }
  return <DynamicCodeBlock lang={langFor(className)} code={String(children).replace(/\n$/, '')} />
}

export function ReferenceMarkdown({body}: ReferenceMarkdownProps): ReactElement {
  return (
    <ReactMarkdown
      remarkPlugins={[remarkGfm]}
      components={{
        a: defaultMdxComponents.a,
        h1: defaultMdxComponents.h1,
        h2: defaultMdxComponents.h2,
        h3: defaultMdxComponents.h3,
        h4: defaultMdxComponents.h4,
        h5: defaultMdxComponents.h5,
        h6: defaultMdxComponents.h6,
        table: defaultMdxComponents.table,
        pre: ({children}) => <>{children}</>,
        code: MarkdownCode,
      }}
    >
      {body}
    </ReactMarkdown>
  )
}
