import {Buffer} from 'node:buffer'
import {existsSync, mkdirSync, writeFileSync} from 'node:fs'
import {dirname, join} from 'node:path'
import {fileURLToPath} from 'node:url'
import process from 'node:process'

import openapiTS, {astToString} from 'openapi-typescript'

import {startNaplServe, type ServeProcess} from '../src/serve-process.ts'

const packageRoot = join(dirname(fileURLToPath(import.meta.url)), '..')
const output = join(packageRoot, 'src', 'generated', 'openapi.ts')
const workspaceRoot = process.env.NAPL_WORKSPACE ?? join(packageRoot, '..', '..')

const banner = `/** Generated from a running napl server's own /openapi.json. Do not edit. */

`

const reason = (error: unknown): string => (error instanceof Error ? error.message : String(error))

const missingBinaryNotice = (error: unknown): string =>
  `@napl-lang/sdk cannot generate its types without a napl binary: set NAPL_BIN to one or run cargo build --release -p napl (${reason(error)})\n`

const startServer = async (workspace: string, optional: boolean): Promise<ServeProcess | null> => {
  try {
    return await startNaplServe({cwd: workspace})
  } catch (error) {
    if (optional) {
      process.stderr.write(missingBinaryNotice(error))
      return null
    }
    process.stderr.write(missingBinaryNotice(error))
    process.exit(1)
  }
}

const writeGeneratedTypes = async (baseUrl: string): Promise<void> => {
  const response = await fetch(`${baseUrl}/openapi.json`)
  if (!response.ok) {
    throw new Error(`the server answered ${String(response.status)} for its own description`)
  }
  const spec = Buffer.from(await response.text(), 'utf8')
  const ast = await openapiTS(spec)
  mkdirSync(dirname(output), {recursive: true})
  writeFileSync(output, `${banner}${astToString(ast)}`)
  process.stdout.write(`wrote ${output}\n`)
}

const main = async (): Promise<void> => {
  const ifMissing = process.argv.includes('--if-missing')
  if (ifMissing && existsSync(output)) {
    process.stdout.write(`${output} is already generated\n`)
    return
  }
  const server = await startServer(workspaceRoot, ifMissing)
  if (!server) return
  try {
    await writeGeneratedTypes(server.baseUrl)
  } finally {
    await server.close()
  }
}

await main()
