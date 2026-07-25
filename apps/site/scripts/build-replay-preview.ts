import {mkdir, writeFile} from 'node:fs/promises'
import {dirname, join, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'
import {validateFixture} from '@napl-lang/editor/replay'
import {REQUIRED_CONTRACT_VERSION} from './replay-contract.ts'
import {buildReplayGraph, previewChecks, previewRegions} from './replay-graph.ts'

const here = dirname(fileURLToPath(import.meta.url))
const siteRoot = resolve(here, '..')
const outDir = join(siteRoot, 'src/fixtures/replay')
const outPath = join(outDir, 'preview.json')

const run = async (): Promise<void> => {
  const fixture = buildReplayGraph()
  const validation = validateFixture(fixture, {requiredContractVersion: REQUIRED_CONTRACT_VERSION})
  if (!validation.valid) {
    const detail = validation.issues.map((issue) => `${issue.where}: ${issue.message}`).join('\n')
    throw new Error(`synthetic preview fixture failed validation, nothing written:\n${detail}`)
  }
  const bundle = {fixture, checks: previewChecks(), regions: previewRegions()}
  await mkdir(outDir, {recursive: true})
  await writeFile(outPath, `${JSON.stringify(bundle, null, 2)}\n`)
  process.stdout.write(`wrote replay preview bundle: ${outPath}\n`)
}

run().catch((error: unknown) => {
  process.stderr.write(`${error instanceof Error ? error.stack : String(error)}\n`)
  process.exitCode = 1
})
