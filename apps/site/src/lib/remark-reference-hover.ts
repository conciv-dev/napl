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

interface CollapseState {
  out: RootContent[]
  openId: string | null
  buffer: RootContent[]
}

function openSection(state: CollapseState, child: RootContent): void {
  const sectionId = openedSectionId(child)
  if (sectionId === null) state.out.push(child)
  else state.openId = sectionId
}

function closeSection(state: CollapseState): void {
  if (state.openId === null) return
  state.out.push(toReferenceHover(state.openId, state.buffer))
  state.openId = null
  state.buffer = []
}

function collapseSections(children: readonly RootContent[]): RootContent[] {
  const state: CollapseState = {out: [], openId: null, buffer: []}
  for (const child of children) {
    if (state.openId === null) openSection(state, child)
    else if (isCloseMarker(child)) closeSection(state)
    else state.buffer.push(child)
  }
  closeSection(state)
  return state.out
}

export function remarkWrapReferenceHoverBlocks() {
  return (tree: Root): void => {
    tree.children = collapseSections(tree.children)
  }
}
