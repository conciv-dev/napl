import type {RenderedDocFixture, RenderedDocMeta} from './layer-inputs'

const fixtureFiles = import.meta.glob<{default: RenderedDocFixture}>('../../fixtures/rendered-docs/*.json')

export interface RenderedDocIndexEntry {
  slug: string
  module: string
  promptPath: string
}

const slugFromPath = (path: string): string => {
  const file = path.slice(path.lastIndexOf('/') + 1)
  return file.slice(0, file.length - '.json'.length)
}

export const renderedDocIndex: RenderedDocIndexEntry[] = Object.keys(fixtureFiles)
  .map((path) => slugFromPath(path))
  .toSorted((a, b) => a.localeCompare(b))
  .map((slug) => ({slug, module: slug, promptPath: slug}))

export function isRenderedDocSlug(slug: string | undefined): slug is string {
  return slug !== undefined && fixtureFiles[`../../fixtures/rendered-docs/${slug}.json`] !== undefined
}

export const defaultRenderedDocSlug = renderedDocIndex[0]?.slug ?? ''

export interface RenderedDocListing {
  slug: string
  meta: RenderedDocMeta
}

export async function loadRenderedDocListings(): Promise<RenderedDocListing[]> {
  const listings = await Promise.all(
    renderedDocIndex.map(async ({slug}) => {
      const fixture = await loadRenderedDoc(slug)
      return {slug, meta: fixture.meta}
    }),
  )
  return listings
}

export async function loadRenderedDoc(slug: string): Promise<RenderedDocFixture> {
  const loader = fixtureFiles[`../../fixtures/rendered-docs/${slug}.json`]
  if (!loader) {
    throw new Error(`unknown rendered-doc fixture: ${slug}`)
  }
  const loaded = await loader()
  return loaded.default
}
