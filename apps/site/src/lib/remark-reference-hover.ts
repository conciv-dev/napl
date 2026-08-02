import type {Blockquote, List, Paragraph, Root, RootContent, Table} from 'mdast'
import type {MdxJsxFlowElement} from 'mdast-util-mdx-jsx'

type HoverableNode = Paragraph | List | Blockquote | Table

const HOVERABLE_TYPES: ReadonlySet<string> = new Set(['paragraph', 'list', 'blockquote', 'table'])

const OPEN_MARKER = /^<!--reference-section:([A-Za-z0-9_-]+)-->$/

export const REFERENCE_SECTION_CLOSE = '<!--/reference-section-->'

export function referenceSectionOpen(sectionId: string): string {
  return `<!--reference-section:${sectionId}-->`
}

function isHoverable(node: RootContent): node is HoverableNode {
  return HOVERABLE_TYPES.has(node.type)
}

function openedSectionId(node: RootContent): string | null {
  if (node.type !== 'html') return null
  return OPEN_MARKER.exec(node.value.trim())?.[1] ?? null
}

function isCloseMarker(node: RootContent): boolean {
  return node.type === 'html' && node.value.trim() === REFERENCE_SECTION_CLOSE
}

function wrapInHoverBlock(node: HoverableNode): MdxJsxFlowElement {
  return {
    type: 'mdxJsxFlowElement',
    name: 'HoverBlock',
    attributes: [],
    children: [node],
  }
}

type FlowChild = MdxJsxFlowElement['children'][number]

function toReferenceHover(sectionId: string, children: readonly RootContent[]): MdxJsxFlowElement {
  return {
    type: 'mdxJsxFlowElement',
    name: 'ReferenceHover',
    attributes: [{type: 'mdxJsxAttribute', name: 'sectionId', value: sectionId}],
    children: children.map((child) => (isHoverable(child) ? wrapInHoverBlock(child) : (child as FlowChild))),
  }
}

function collapseSections(children: readonly RootContent[]): RootContent[] {
  const out: RootContent[] = []
  let openId: string | null = null
  let buffer: RootContent[] = []
  for (const child of children) {
    if (openId === null) {
      const sectionId = openedSectionId(child)
      if (sectionId === null) out.push(child)
      else openId = sectionId
      continue
    }
    if (isCloseMarker(child)) {
      out.push(toReferenceHover(openId, buffer))
      openId = null
      buffer = []
      continue
    }
    buffer.push(child)
  }
  if (openId !== null) out.push(toReferenceHover(openId, buffer))
  return out
}

export function remarkWrapReferenceHoverBlocks() {
  return (tree: Root): void => {
    tree.children = collapseSections(tree.children)
  }
}
