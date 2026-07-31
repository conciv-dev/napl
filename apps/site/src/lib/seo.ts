export const SITE = 'https://napl.dev'

export interface PageMetaInput {
  title: string
  description: string
}

export interface RouteMatchLike {
  pathname: string
}

export function leafPathname(matches: readonly RouteMatchLike[]): string {
  return matches.at(-1)?.pathname ?? '/'
}

export function canonicalUrl(matches: readonly RouteMatchLike[]): string {
  return `${SITE}${leafPathname(matches)}`
}

export function pageMeta({title, description}: PageMetaInput) {
  return [
    {title},
    {name: 'description', content: description},
    {property: 'og:title', content: title},
    {property: 'og:description', content: description},
    {name: 'twitter:title', content: title},
    {name: 'twitter:description', content: description},
  ]
}
