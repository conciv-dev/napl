import {createServerFn} from '@tanstack/react-start'
import {notFound} from '@tanstack/react-router'
import {queryOptions} from '@tanstack/react-query'
import {sectionSources, gitSha, type ReferenceSource} from './reference-sources.gen'
import {gitConfig} from './shared'

export type {ReferenceSource}

export const getSectionSources = createServerFn({method: 'GET'})
  .validator((sectionId: string) => sectionId)
  .handler(({data: sectionId}) => {
    const sources = sectionSources[sectionId]
    if (!sources) throw notFound()
    return sources
  })

export function githubUrlFor(path: string, lines: [number, number] | null): string {
  const base = `https://github.com/${gitConfig.user}/${gitConfig.repo}/blob/${gitSha}/${path}`
  return lines ? `${base}#L${lines[0]}-L${lines[1]}` : base
}

export const sectionSourcesQueryOptions = (sectionId: string) =>
  queryOptions({
    queryKey: ['reference-section-sources', sectionId],
    queryFn: () => getSectionSources({data: sectionId}),
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: Number.POSITIVE_INFINITY,
  })
