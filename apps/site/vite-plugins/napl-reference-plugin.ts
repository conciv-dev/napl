import type {Plugin} from 'vite'
import {
  closeReferenceEnvelope,
  fetchEnvelopeDirect,
  setReferenceDevMode,
  subscribeReferenceEvents,
} from '../src/lib/reference-envelope.server'
import {parseReferenceModules, type ReferenceFence, type ReferenceModule} from '../src/lib/reference-envelope-types'
import {referenceFenceSources} from '../src/lib/reference-hover-assets.server'
import {writeReferenceContent} from '../src/lib/reference-content.server'

function fenceIdFromUrl(url: string | undefined): string | null {
  if (!url) return null
  const match = /^\/reference-sources\/([^/]+)\.json$/.exec(url.split('?')[0] ?? '')
  return match?.[1] ?? null
}

function fencesOf(modules: readonly ReferenceModule[]): ReferenceFence[] {
  return modules.flatMap((module) => module.sections.flatMap((section) => section.fences))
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
        const fenceId = fenceIdFromUrl(req.url)
        if (fenceId === null) {
          next()
          return
        }
        const fence = fencesOf(cachedModules).find((candidate) => candidate.id === fenceId)
        const sources = fence ? referenceFenceSources(fence) : []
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
      for (const fence of fencesOf(modules)) {
        const sources = referenceFenceSources(fence)
        if (sources.length === 0) continue
        this.emitFile({
          type: 'asset',
          fileName: `reference-sources/${fence.id}.json`,
          source: JSON.stringify(sources),
        })
      }
    },
    async closeBundle() {
      await closeReferenceEnvelope()
    },
  }
}
