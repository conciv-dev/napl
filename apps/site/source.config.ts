import {defineConfig, defineDocs} from 'fumadocs-mdx/config'
import {remarkMdxMermaid, remarkDirectiveAdmonition} from 'fumadocs-core/mdx-plugins'
import remarkDirective from 'remark-directive'
import {naplLanguage, maplLanguage, naplHelpLanguage} from '@napl-lang/grammar'
import {lessonFrontmatterSchema} from './src/lib/tutorial-schema'
import {remarkReferenceDirectives, remarkWrapReferenceHoverBlocks} from './src/lib/remark-reference-directives'
import type {Nodes, Parents, Root, RootContent} from 'mdast'
import type {Info, State} from 'mdast-util-to-markdown'

function referenceFilterElement(node: Nodes): boolean | 'children-only' {
  if (node.type !== 'mdxJsxFlowElement' && node.type !== 'mdxJsxTextElement') return true
  switch (node.name) {
    case 'ReferenceHover':
    case 'HoverBlock':
    case 'ReferenceGuarantees':
      return 'children-only'
    default:
      return true
  }
}

function calloutTypeOf(node: Nodes): string {
  if (node.type !== 'mdxJsxFlowElement') return 'info'
  const attribute = node.attributes.find((a) => 'name' in a && a.name === 'type')
  const value = attribute && 'value' in attribute ? attribute.value : null
  return typeof value === 'string' ? value : 'info'
}

function calloutChildrenOf(node: Nodes, name: string): Nodes[] {
  if (node.type !== 'mdxJsxFlowElement') return []
  const found = node.children.find((child) => child.type === 'mdxJsxFlowElement' && child.name === name)
  return found && found.type === 'mdxJsxFlowElement' ? found.children : []
}

function referenceStringify(node: Nodes, _parent: Parents | undefined, state: State, info: Info): string | undefined {
  if (node.type !== 'mdxJsxFlowElement' || node.name !== 'CalloutContainer') return undefined
  const type = calloutTypeOf(node)
  const kind = type === 'warning' || type === 'warn' ? 'WARNING' : 'NOTE'
  const bodyChildren = calloutChildrenOf(node, 'CalloutDescription')
  const root: Root = {type: 'root', children: bodyChildren as RootContent[]}
  const body = state.containerFlow(root, info)
  const quoted = body
    .split('\n')
    .map((line) => (line.length > 0 ? `> ${line}` : '>'))
    .join('\n')
  return `> [!${kind}]\n${quoted}`
}

export const docs = defineDocs({
  dir: 'content/docs',
  docs: {
    postprocess: {
      includeProcessedMarkdown: {
        filterElement: referenceFilterElement,
        stringify: referenceStringify,
      },
    },
  },
})

export const tutorial = defineDocs({
  dir: 'content/tutorial',
  docs: {
    files: ['**/lesson.mdx'],
    schema: lessonFrontmatterSchema,
  },
  meta: {
    files: ['**/meta.json'],
  },
})

const naplHelpLang = {...naplHelpLanguage, name: 'napl-help'}

export default defineConfig({
  mdxOptions: {
    remarkPlugins: [
      remarkMdxMermaid,
      remarkDirective,
      remarkDirectiveAdmonition,
      remarkReferenceDirectives,
      remarkWrapReferenceHoverBlocks,
    ],
    rehypeCodeOptions: {
      themes: {
        light: 'github-light',
        dark: 'github-dark',
      },
      langs: [naplLanguage, maplLanguage, naplHelpLang, 'yaml', 'markdown'],
    },
  },
})
