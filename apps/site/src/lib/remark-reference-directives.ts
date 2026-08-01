export interface MdNode {
  type: string
  name?: string
  attributes?: unknown
  children?: MdNode[]
  meta?: string | null
  lang?: string | null
  value?: string
}

function directiveAttributes(node: MdNode): Record<string, string | null | undefined> {
  return (node.attributes as Record<string, string | null | undefined> | undefined) ?? {}
}

interface WalkResult {
  replacement: MdNode[]
  consumed: number
}

interface WalkContext {
  parent: MdNode | null
}

type Handler = (nodes: MdNode[], index: number, ctx: WalkContext) => WalkResult

function unwrapDocs(nodes: MdNode[], index: number, _ctx: WalkContext): WalkResult {
  const node = nodes[index]
  if (!node) return {replacement: [], consumed: 1}
  return {replacement: node.children ?? [], consumed: 1}
}

function titledExample(nodes: MdNode[], index: number, _ctx: WalkContext): WalkResult {
  const node = nodes[index]
  if (!node) return {replacement: [], consumed: 1}
  const children = node.children ?? []
  const code = children.find((child) => child.type === 'code')
  const title = directiveAttributes(node).name
  if (!code) return {replacement: children, consumed: 1}
  if (title) code.meta = `title="${title.replace(/"/g, '&quot;')}"`
  return {replacement: [code], consumed: 1}
}

const REGISTRY: Record<string, Handler> = {
  docs: unwrapDocs,
  example: titledExample,
}

function isDroppedName(name: string): boolean {
  return name.startsWith('x-')
}

function isContainerDirective(node: MdNode): boolean {
  return node.type === 'containerDirective'
}

function walkList(nodes: MdNode[], parent: MdNode | null): MdNode[] {
  const out: MdNode[] = []
  let index = 0
  const ctx: WalkContext = {parent}
  while (index < nodes.length) {
    const node = nodes[index]
    if (!node) {
      index += 1
      continue
    }
    if (node.children) node.children = walkList(node.children, node)
    if (isContainerDirective(node)) {
      const name = node.name ?? ''
      if (isDroppedName(name)) {
        index += 1
        continue
      }
      const handler = REGISTRY[name]
      if (handler) {
        const result = handler(nodes, index, ctx)
        out.push(...result.replacement)
        index += result.consumed
        continue
      }
      out.push(node)
      index += 1
      continue
    }
    out.push(node)
    index += 1
  }
  return out
}

export function remarkReferenceDirectives() {
  return (tree: MdNode): void => {
    tree.children = walkList(tree.children ?? [], null)
  }
}

const HOVERABLE_TYPES = new Set(['paragraph', 'list', 'blockquote', 'table'])

function isHoverable(node: MdNode): boolean {
  return HOVERABLE_TYPES.has(node.type)
}

function wrapInHoverBlock(node: MdNode): MdNode {
  return {
    type: 'mdxJsxFlowElement',
    name: 'HoverBlock',
    attributes: [] as unknown as MdNode['attributes'],
    children: [node],
  }
}

function containsLink(node: MdNode): boolean {
  if (node.type === 'link' || node.type === 'linkReference') return true
  return (node.children ?? []).some(containsLink)
}

function sectionIdOf(node: MdNode): string {
  const attributes = node.attributes as Array<{name?: string; value?: unknown}> | undefined
  const sectionIdAttr = attributes?.find((attribute) => attribute.name === 'sectionId')
  return typeof sectionIdAttr?.value === 'string' ? sectionIdAttr.value : '(unknown section)'
}

function wrapReferenceHoverChildren(node: MdNode): void {
  for (const child of node.children ?? []) wrapReferenceHoverChildren(child)
  if (node.type !== 'mdxJsxFlowElement' || node.name !== 'ReferenceHover') return
  node.children = (node.children ?? []).map((child) => {
    if (!isHoverable(child)) return child
    if (containsLink(child)) {
      throw new Error(
        `remarkWrapReferenceHoverBlocks: section ${sectionIdOf(node)} wraps a link inside a role="button" HoverBlock, nesting interactive elements`,
      )
    }
    return wrapInHoverBlock(child)
  })
}

export function remarkWrapReferenceHoverBlocks() {
  return (tree: MdNode): void => {
    wrapReferenceHoverChildren(tree)
  }
}
