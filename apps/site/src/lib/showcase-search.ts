export type ShowcaseView = 'source' | 'doc'

export interface ShowcaseSearch {
  module?: string
  view?: 'doc'
  layers?: string
}

const LAYER_CODES = new Set(['a', 'm', 'd', 'r'])

function isLayersParam(value: unknown): value is string {
  if (typeof value !== 'string' || value.length === 0) return false
  if (value === '0') return true
  const seen = new Set<string>()
  for (const code of value) {
    if (!LAYER_CODES.has(code) || seen.has(code)) return false
    seen.add(code)
  }
  return true
}

export function validateShowcaseSearch(search: Record<string, unknown>): ShowcaseSearch {
  const result: ShowcaseSearch = {}
  const raw = search.module
  if (typeof raw === 'string' && raw.length > 0) result.module = raw
  if (search.view === 'doc') result.view = 'doc'
  if (isLayersParam(search.layers)) result.layers = search.layers
  return result
}

export function resolveShowcaseModule(requested: string | undefined, modules: readonly string[]): string {
  const fallback = modules[0] ?? ''
  if (requested === undefined) return fallback
  return modules.includes(requested) ? requested : fallback
}

export function showcaseSearchFor(module: string, modules: readonly string[]): ShowcaseSearch {
  const fallback = modules[0] ?? ''
  if (module === '' || module === fallback) return {}
  return {module}
}
