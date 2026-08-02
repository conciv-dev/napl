import {defineConfig, defineDocs} from 'fumadocs-mdx/config'
import {remarkMdxMermaid} from 'fumadocs-core/mdx-plugins'
import {remarkAlert} from 'remark-github-blockquote-alert'
import {naplLanguage, maplLanguage, naplHelpLanguage} from '@napl-lang/grammar'
import {lessonFrontmatterSchema} from './src/lib/tutorial-schema'
import {remarkWrapReferenceHoverBlocks} from './src/lib/remark-reference-hover'
import {remarkFixMetaOnlyFences} from './src/lib/remark-reference-fences'
import {remarkGithubAlertCallout} from './src/lib/remark-github-alert-callout'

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

const naplHelpLang = {...naplHelpLanguage, name: 'napl-help'}

export default defineConfig({
  mdxOptions: {
    remarkPlugins: [
      remarkMdxMermaid,
      remarkFixMetaOnlyFences,
      remarkAlert,
      remarkWrapReferenceHoverBlocks,
      remarkGithubAlertCallout,
    ],
    rehypeCodeOptions: {
      themes: {
        light: 'github-light',
        dark: 'github-dark',
      },
      langs: [naplLanguage, maplLanguage, naplHelpLang, 'bash', 'yaml', 'markdown'],
      langAlias: {cli: 'bash'},
    },
  },
})
