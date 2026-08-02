import type {Code, Root, RootContent} from 'mdast'
import {childrenOf} from './mdast-children'

function visitCodeNodes(node: RootContent | Root, visit: (code: Code) => void): void {
  if (node.type === 'code') {
    visit(node)
    return
  }
  for (const child of childrenOf(node)) visitCodeNodes(child, visit)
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
