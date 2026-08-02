import type {Code, Root, RootContent} from 'mdast'

function visitCodeNodes(node: RootContent | Root, visit: (code: Code) => void): void {
  if (node.type === 'code') {
    visit(node)
    return
  }
  const children = 'children' in node ? node.children : undefined
  if (!Array.isArray(children)) return
  for (const child of children as RootContent[]) visitCodeNodes(child, visit)
}

export function remarkFixMetaOnlyFences() {
  return (tree: Root): void => {
    visitCodeNodes(tree, (code) => {
      if (!code.lang || !code.lang.includes('=')) return
      code.meta = code.meta ? `${code.lang} ${code.meta}` : code.lang
      code.lang = 'cli'
    })
  }
}
