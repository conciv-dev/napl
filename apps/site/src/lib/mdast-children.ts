import type {Root, RootContent} from 'mdast'

export function childrenOf(node: Root | RootContent): RootContent[] {
  const children = 'children' in node ? node.children : undefined
  return Array.isArray(children) ? (children as RootContent[]) : []
}
