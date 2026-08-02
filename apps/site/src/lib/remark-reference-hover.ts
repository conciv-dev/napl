import type {Blockquote, List, Paragraph, Root, RootContent, Table} from 'mdast'
import type {MdxJsxFlowElement} from 'mdast-util-mdx-jsx'

type HoverableNode = Paragraph | List | Blockquote | Table

const HOVERABLE_TYPES: ReadonlySet<string> = new Set(['paragraph', 'list', 'blockquote', 'table'])

function isHoverable(node: RootContent): node is HoverableNode {
  return HOVERABLE_TYPES.has(node.type)
}

function isReferenceHover(node: Root | RootContent): node is MdxJsxFlowElement {
  return node.type === 'mdxJsxFlowElement' && (node as MdxJsxFlowElement).name === 'ReferenceHover'
}

function wrapInHoverBlock(node: HoverableNode): MdxJsxFlowElement {
  return {
    type: 'mdxJsxFlowElement',
    name: 'HoverBlock',
    attributes: [],
    children: [node],
  }
}

function wrapChildren(node: MdxJsxFlowElement): void {
  node.children = (node.children ?? []).map((child) =>
    isHoverable(child as RootContent) ? wrapInHoverBlock(child as HoverableNode) : child,
  )
}

function walk(node: Root | RootContent): void {
  if (isReferenceHover(node)) wrapChildren(node)
  const children = 'children' in node ? node.children : undefined
  if (!Array.isArray(children)) return
  for (const child of children as RootContent[]) walk(child)
}

export function remarkWrapReferenceHoverBlocks() {
  return (tree: Root): void => {
    walk(tree)
  }
}
