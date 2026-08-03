import type {Blockquote, Root, RootContent} from 'mdast'
import type {MdxJsxFlowElement} from 'mdast-util-mdx-jsx'
import {childrenOf} from './mdast-children'

const CALLOUT_TYPE_BY_ALERT: Record<string, string> = {
  note: 'info',
  tip: 'idea',
  important: 'info',
  warning: 'warn',
  caution: 'error',
}

const ALERT_CLASS = 'markdown-alert'
const ALERT_PREFIX = `${ALERT_CLASS}-`
const ALERT_TITLE_CLASS = `${ALERT_PREFIX}title`

function hastClassName(node: RootContent): unknown {
  const data = node.data as {hProperties?: {className?: unknown}} | undefined
  return data?.hProperties?.className
}

function classNames(node: RootContent): readonly string[] {
  const value = hastClassName(node)
  if (Array.isArray(value)) return value.filter((entry): entry is string => typeof entry === 'string')
  return typeof value === 'string' ? value.split(' ') : []
}

function alertName(node: RootContent): string {
  const names = classNames(node)
  if (!names.includes(ALERT_CLASS)) return ''
  const marker = names.find((name) => name.startsWith(ALERT_PREFIX) && name !== ALERT_TITLE_CLASS)
  return marker === undefined ? '' : marker.slice(ALERT_PREFIX.length)
}

function alertType(node: RootContent): string | null {
  if (node.type !== 'blockquote') return null
  return CALLOUT_TYPE_BY_ALERT[alertName(node)] ?? null
}

function isInjectedTitle(node: RootContent): boolean {
  return classNames(node).includes(ALERT_TITLE_CLASS)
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
  const children = childrenOf(node)
  if (children.length === 0) return
  const converted = children.map((child) => {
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
