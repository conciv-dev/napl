import {queryOptions} from '@tanstack/react-query'
import {gitConfig} from './shared'

export type ReferenceSource = {
  readonly path: string
  readonly lines: readonly [number, number] | null
  readonly code: string | null
  readonly stale: boolean
  readonly truncated: boolean
  readonly truncatedAtLine: number | null
}

export function githubUrlFor(path: string, lines: readonly [number, number] | null): string {
  const base = `https://github.com/${gitConfig.user}/${gitConfig.repo}/blob/${gitConfig.branch}/${path}`
  return lines ? `${base}#L${String(lines[0])}-L${String(lines[1])}` : base
}

async function fetchSectionSources(sectionId: string): Promise<ReferenceSource[]> {
  const response = await fetch(`/reference-sources/${sectionId}.json`)
  if (!response.ok) return []
  return (await response.json()) as ReferenceSource[]
}

export const sectionSourcesQueryOptions = (sectionId: string) =>
  queryOptions({
    queryKey: ['reference-section-sources', sectionId],
    queryFn: () => fetchSectionSources(sectionId),
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: Number.POSITIVE_INFINITY,
  })
