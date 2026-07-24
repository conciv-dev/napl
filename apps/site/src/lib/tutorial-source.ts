import {loader} from 'fumadocs-core/source'
import {tutorial} from 'collections/server'

export const tutorialSource = loader({
  source: tutorial.toFumadocsSource(),
  baseUrl: '/tutorial',
})
