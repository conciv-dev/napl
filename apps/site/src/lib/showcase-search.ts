export interface ShowcaseSearch {
  module?: string
}

export function validateShowcaseSearch(search: Record<string, unknown>): ShowcaseSearch {
  const raw = search.module
  return typeof raw === 'string' && raw.length > 0 ? {module: raw} : {}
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
