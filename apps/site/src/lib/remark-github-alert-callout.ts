import type {Blockquote, Root, RootContent} from 'mdast'
import type {MdxJsxFlowElement} from 'mdast-util-mdx-jsx'

const CALLOUT_TYPE_BY_ALERT: Record<string, string> = {
  note: 'info',
  tip: 'idea',
  important: 'info',
  warning: 'warn',
  caution: 'error',
}

function classNames(node: RootContent): readonly string[] {
  const properties = (node.data as {hProperties?: {className?: unknown}} | undefined)?.hProperties
  const value = properties?.className
  if (Array.isArray(value)) return value.filter((entry): entry is string => typeof entry === 'string')
  return typeof value === 'string' ? value.split(' ') : []
}

function alertType(node: RootContent): string | null {
  if (node.type !== 'blockquote') return null
  const names = classNames(node)
  if (!names.includes('markdown-alert')) return null
  const marker = names.find((name) => name.startsWith('markdown-alert-') && name !== 'markdown-alert-title')
  const alert = marker?.slice('markdown-alert-'.length) ?? ''
  return CALLOUT_TYPE_BY_ALERT[alert] ?? null
}

function isInjectedTitle(node: RootContent): boolean {
  return classNames(node).includes('markdown-alert-title')
}

function toCallout(node: Blockquote, type: string): MdxJsxFlowElement {
  return {
    type: 'mdxJsxFlowElement',
    name: 'Callout',
    attributes: [{type: 'mdxJsxAttribute', name: 'type', value: type}],
    children: node.children.filter((child) => !isInjectedTitle(child)),
  }
}

function convert(node: Root | RootContent): void {
  const children = 'children' in node ? node.children : undefined
  if (!Array.isArray(children)) return
  const converted = (children as RootContent[]).map((child) => {
    const type = alertType(child)
    return type === null ? child : toCallout(child as Blockquote, type)
  })
  ;(node as {children: RootContent[]}).children = converted
  for (const child of converted) convert(child)
}

export function remarkGithubAlertCallout() {
  return (tree: Root): void => {
    convert(tree)
  }
}
