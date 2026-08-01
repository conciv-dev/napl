import {defineConfig, defineDocs} from 'fumadocs-mdx/config'
import {remarkMdxMermaid, remarkDirectiveAdmonition} from 'fumadocs-core/mdx-plugins'
import {pageSchema} from 'fumadocs-core/source/schema'
import remarkDirective from 'remark-directive'
import {z} from 'zod'
import {naplLanguage, maplLanguage, naplHelpLanguage} from '@napl-lang/grammar'
import {lessonFrontmatterSchema} from './src/lib/tutorial-schema'
import {remarkReferenceDirectives, remarkWrapReferenceHoverBlocks} from './src/lib/remark-reference-directives'
import type {Nodes, Parents, Root, RootContent} from 'mdast'
import type {Info, State} from 'mdast-util-to-markdown'

const referenceFrontmatterSchema = pageSchema.extend({
  promptPath: z.string().optional(),
  preambleLines: z.tuple([z.number(), z.number()]).optional(),
})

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
  if (node.type !== 'mdxJsxFlowElement') return undefined
  if (node.name === 'CalloutContainer') {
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
  if (node.name === 'ReferenceHover' || node.name === 'HoverBlock') {
    const root: Root = {type: 'root', children: node.children as RootContent[]}
    return state.containerFlow(root, info)
  }
  return undefined
}

export const docs = defineDocs({
  dir: 'content/docs',
  docs: {
    schema: referenceFrontmatterSchema,
    postprocess: {
      includeProcessedMarkdown: {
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
