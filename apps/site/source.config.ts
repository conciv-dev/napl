import {defineConfig, defineDocs} from 'fumadocs-mdx/config'
import {remarkMdxMermaid} from 'fumadocs-core/mdx-plugins'
import {naplLanguage, maplLanguage, naplHelpLanguage} from '@napl-lang/grammar'
import {lessonFrontmatterSchema} from './src/lib/tutorial-schema'

export const docs = defineDocs({
  dir: 'content/docs',
  docs: {
    postprocess: {
      includeProcessedMarkdown: true,
    },
  },
})

export const tutorial = defineDocs({
  dir: 'content/tutorial',
  docs: {
    files: ['**/lesson.mdx'],
    schema: lessonFrontmatterSchema,
  },
  meta: {
    files: ['**/meta.json'],
  },
})

const naplLang = {...naplLanguage, name: 'napl'}
const maplLang = {...maplLanguage, name: 'mapl'}
const naplHelpLang = {...naplHelpLanguage, name: 'napl-help'}

export default defineConfig({
  mdxOptions: {
    remarkPlugins: [remarkMdxMermaid],
    rehypeCodeOptions: {
      themes: {
        light: 'github-light',
        dark: 'github-dark',
      },
      langs: [naplLang, maplLang, naplHelpLang, 'yaml', 'markdown'],
    },
  },
})
