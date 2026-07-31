import {describe, expect, it} from 'vitest'
import {referenceModule} from '@/lib/reference'
import {referenceModuleMarkdown} from '@/lib/reference-markdown-export'

const EXPECTED_QUERY_MARKDOWN = `# Querying the store

Read everything napl knows with one verb.

Depends on: napl

Everything napl knows lives in one canonical JSON document: modules,
sections, owned files, attribution, test cases, history. \`napl q\`
evaluates a jq expression against that document, and \`napl prompt\`
builds agent context from the same tree. There is no other read
surface to learn.

## napl q

\`napl q\` is jq over the store: same expression language, same flags,
same reflexes. The expression is required; \`.\` spells the whole
document explicitly.

read the head:

\`\`\`
napl q '.head'
\`\`\`

list every module:

\`\`\`
napl q '.modules[].name'
\`\`\`

> [!NOTE]
> Piping works by construction: any napl command's JSON output feeds
> back through an expression, as in \`napl status | napl q '.pending' -\`.

Pinned guarantees for this section (9):
- q accepts the compact flag as a synonym of the default output
- q compact composes with raw output changing nothing
- q evaluates a jq expression over the document
- q evaluates an expression over stdin when the input is a dash
- q raw output emits string contents without quotes exactly as jq dash r
- q refuses impure builtins
- q rejects an invalid expression without touching the store
- q without an expression is a usage error teaching the explicit dot
- the document serves a heading outline with body line numbers
`

describe('reference module markdown export', () => {
  it('serializes the query module to a pinned markdown string', () => {
    const module = referenceModule('query')
    if (!module) throw new Error('query module missing from the reference fixture')
    expect(referenceModuleMarkdown(module)).toBe(EXPECTED_QUERY_MARKDOWN)
  })
})
