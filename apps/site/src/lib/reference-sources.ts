import {createServerFn} from '@tanstack/react-start'
import {setResponseHeader} from '@tanstack/react-start/server'
import {notFound} from '@tanstack/react-router'
import {queryOptions} from '@tanstack/react-query'
import type {ReferenceSource} from './reference-sources.gen'
import {gitSha} from './reference-git-sha.gen'
import {gitConfig} from './shared'

export type {ReferenceSource}

export const getSectionSources = createServerFn({method: 'GET'})
  .validator((data: {sectionId: string; gitSha: string}) => data)
  .handler(async ({data}) => {
    const {sectionSources} = await import('./reference-sources.gen')
    const sources = sectionSources[data.sectionId]
    if (!sources) throw notFound()
    setResponseHeader('cache-control', 'public, max-age=31536000, immutable')
    return sources
  })

export function githubUrlFor(path: string, lines: [number, number] | null): string {
  const base = `https://github.com/${gitConfig.user}/${gitConfig.repo}/blob/${gitSha}/${path}`
  return lines ? `${base}#L${lines[0]}-L${lines[1]}` : base
}

export const sectionSourcesQueryOptions = (sectionId: string) =>
  queryOptions({
    queryKey: ['reference-section-sources', sectionId, gitSha],
    queryFn: () => getSectionSources({data: {sectionId, gitSha}}),
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: Number.POSITIVE_INFINITY,
  })
