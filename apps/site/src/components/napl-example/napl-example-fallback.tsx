import {DynamicCodeBlock} from 'fumadocs-ui/components/dynamic-codeblock'
import type {ReactElement} from 'react'

export interface NaplExampleFallbackProps {
  code: string
  name: string
  title: string | undefined
}

const LANG_BY_EXTENSION: Record<string, string> = {
  ts: 'typescript',
  tsx: 'typescript',
  js: 'javascript',
  jsx: 'javascript',
  mjs: 'javascript',
  cjs: 'javascript',
  json: 'json',
  toml: 'toml',
  rs: 'rust',
}

const shikiLangForFilename = (name: string): string => {
  const parts = name.toLowerCase().split('.')
  const extension = parts.length > 1 ? (parts.at(-1) ?? '') : ''
  return LANG_BY_EXTENSION[extension] ?? 'yaml'
}

export function NaplExampleFallback({code, name, title}: NaplExampleFallbackProps): ReactElement {
  return (
    <DynamicCodeBlock
      lang={shikiLangForFilename(name)}
      code={code}
      codeblock={{title, className: 'napl-example__fallback my-0'}}
    />
  )
}
