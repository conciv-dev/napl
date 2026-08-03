import {execFile} from 'node:child_process'
import {resolve} from 'node:path'
import {promisify} from 'node:util'

const run = promisify(execFile)

export const repoRoot = resolve(import.meta.dirname, '../../../..')

const naplBin = process.env.NAPL_BIN ?? resolve(repoRoot, 'target/debug/napl')

const MISSING_BINARY =
  `the napl binary could not be run as "${naplBin}". Set NAPL_BIN to an absolute path to a built ` +
  'napl binary. These gates never skip: a reference surface that has drifted from the envelope is ' +
  'the exact failure they exist to catch.'

export interface EnvelopeFence {
  markdown: string
}

export interface EnvelopeSection {
  markdown: string
  fences?: EnvelopeFence[]
}

export interface EnvelopeModule {
  name: string
  title: string
  description: string
  markdown: string
  sections: EnvelopeSection[]
}

export const carriesDocs = (module: EnvelopeModule): boolean =>
  module.markdown.trim().length > 0 || module.sections.some((section) => section.markdown.trim().length > 0)

export const escapeForName = (value: string): string => value.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')

export const committedModules = async (): Promise<EnvelopeModule[]> => {
  let envelope: string
  try {
    envelope = (await run(naplBin, ['q', '.', '--output=markdown'], {cwd: repoRoot, maxBuffer: 64 * 1024 * 1024}))
      .stdout
  } catch (error) {
    throw new Error(MISSING_BINARY, {cause: error})
  }
  return (JSON.parse(envelope) as {modules: EnvelopeModule[]}).modules
}

export const documentedModules = async (): Promise<EnvelopeModule[]> => (await committedModules()).filter(carriesDocs)

export const undocumentedModules = async (): Promise<EnvelopeModule[]> =>
  (await committedModules()).filter((module) => !carriesDocs(module))

const renderedMarkdown = (module: EnvelopeModule): string =>
  [
    module.markdown,
    ...module.sections.flatMap((section) => (section.fences ?? []).map((fence) => fence.markdown)),
  ].join('\n')

export const sectionHeadingsOf = (module: EnvelopeModule): string[] =>
  renderedMarkdown(module)
    .split('\n')
    .filter((line) => line.startsWith('## '))
    .map((line) => line.slice(3).trim())

export const exampleTitlesOf = (module: EnvelopeModule): string[] =>
  Array.from(renderedMarkdown(module).matchAll(/^```\S*\s+title="([^"]+)"/gm))
    .map(([, title]) => title)
    .filter((title): title is string => title !== undefined)
