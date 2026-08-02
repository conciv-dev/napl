import type {Plugin} from 'vite'
import {
  closeReferenceEnvelope,
  fetchEnvelopeDirect,
  setReferenceDevMode,
  subscribeReferenceEvents,
} from '../src/lib/reference-envelope.server'
import {parseReferenceModules, type ReferenceModule} from '../src/lib/reference-envelope-types'
import {referenceSectionSources} from '../src/lib/reference-hover-assets.server'
import {writeReferenceContent} from '../src/lib/reference-content.server'

function sectionIdFromUrl(url: string | undefined): string | null {
  if (!url) return null
  const match = /^\/reference-sources\/([^/]+)\.json$/.exec(url.split('?')[0] ?? '')
  return match?.[1] ?? null
}

export function naplReferencePlugin(): Plugin {
  let isDevServer = false
  let cachedModules: ReferenceModule[] = []

  return {
    name: 'napl-reference-plugin',
    enforce: 'pre',
    async config(_config, {command}) {
      isDevServer = command === 'serve'
      setReferenceDevMode(isDevServer)
      cachedModules = await writeReferenceContent()
    },
    configureServer(server) {
      if (!isDevServer) return
      server.middlewares.use((req, res, next) => {
        const sectionId = sectionIdFromUrl(req.url)
        if (sectionId === null) {
          next()
          return
        }
        const section = cachedModules
          .flatMap((module) => module.sections)
          .find((candidate) => candidate.id === sectionId)
        const sources = section ? referenceSectionSources(section) : []
        res.setHeader('content-type', 'application/json')
        res.end(JSON.stringify(sources))
      })
      const controller = new AbortController()
      void subscribeReferenceEvents(() => {
        void writeReferenceContent().then((modules) => {
          cachedModules = modules
        })
      }, controller.signal)
      server.httpServer?.once('close', () => {
        controller.abort()
        void closeReferenceEnvelope()
      })
    },
    async generateBundle() {
      if (this.environment.name !== 'client') return
      const envelope = await fetchEnvelopeDirect()
      const modules = parseReferenceModules(envelope)
      for (const module of modules) {
        for (const section of module.sections) {
          const sources = referenceSectionSources(section)
          if (sources.length === 0) continue
          this.emitFile({
            type: 'asset',
            fileName: `reference-sources/${section.id}.json`,
            source: JSON.stringify(sources),
          })
        }
      }
    },
    async closeBundle() {
      await closeReferenceEnvelope()
    },
  }
}
