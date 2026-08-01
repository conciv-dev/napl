import {createFileRoute} from '@tanstack/react-router'
import {source} from '@/lib/source'
import {createSearchAPI} from 'fumadocs-core/search/server'
import type {StructuredData} from 'fumadocs-core/mdx-plugins'
import {findPath, type Root as PageTreeRoot} from 'fumadocs-core/page-tree'

type LazyStructuredData = StructuredData | (() => StructuredData | Promise<StructuredData>)

async function resolveStructuredData(data: LazyStructuredData): Promise<StructuredData> {
  return typeof data === 'function' ? await data() : data
}

function isBreadcrumbName(name: unknown): name is string {
  return typeof name === 'string' && name.length > 0
}

function dedupeConsecutive(names: string[]): string[] {
  return names.filter((name, index) => index === 0 || name !== names[index - 1])
}

function mdxBreadcrumbs(pageTree: PageTreeRoot, url: string): string[] | undefined {
  const path = findPath(pageTree.children, (node) => node.type === 'page' && node.url === url)
  if (!path) return undefined
  const trail = [...path]
  trail.pop()
  const breadcrumbs: string[] = []
  if (isBreadcrumbName(pageTree.name)) breadcrumbs.push(pageTree.name)
  for (const segment of trail) {
    if (isBreadcrumbName(segment.name)) breadcrumbs.push(segment.name)
  }
  return dedupeConsecutive(breadcrumbs)
}

async function buildIndexes() {
  const pageTree = source.getPageTree()
  const mdxIndexes = await Promise.all(
    source.getPages().map(async (page) => ({
      id: page.url,
      title: page.data.title,
      description: page.data.description,
      breadcrumbs: mdxBreadcrumbs(pageTree, page.url),
      url: page.url,
      structuredData: await resolveStructuredData(page.data.structuredData),
    })),
  )

  return mdxIndexes
}

const server = createSearchAPI('advanced', {
  language: 'english',
  indexes: buildIndexes,
})

export const Route = createFileRoute('/api/search')({
  server: {
    handlers: {
      GET: async ({request}) => server.GET(request),
    },
  },
})
