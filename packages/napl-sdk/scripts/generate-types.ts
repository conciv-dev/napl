import {Buffer} from 'node:buffer'
import {existsSync, mkdirSync, writeFileSync} from 'node:fs'
import {dirname, join} from 'node:path'
import {fileURLToPath} from 'node:url'
import process from 'node:process'

import openapiTS, {astToString} from 'openapi-typescript'

import {startNaplServe, type ServeProcess} from '../src/serve-process.ts'

const packageRoot = join(dirname(fileURLToPath(import.meta.url)), '..')
const output = join(packageRoot, 'src', 'generated', 'openapi.ts')

const banner = `/** Generated from a running napl server's own /openapi.json. Do not edit. */

`

const reason = (error: unknown): string => (error instanceof Error ? error.message : String(error))

const startServer = async (workspace: string): Promise<ServeProcess> => {
  try {
    return await startNaplServe({cwd: workspace})
  } catch (error) {
    process.stderr.write(
      `@napl-lang/sdk cannot generate its types without a napl binary: set NAPL_BIN to one or run cargo build --release -p napl (${reason(error)})\n`,
    )
    process.exit(1)
  }
}

const main = async (): Promise<void> => {
  if (process.argv.includes('--if-missing') && existsSync(output)) {
    process.stdout.write(`${output} is already generated\n`)
    return
  }
  const workspace = process.env.NAPL_WORKSPACE ?? join(packageRoot, '..', '..')
  const server = await startServer(workspace)
  try {
    const response = await fetch(`${server.baseUrl}/openapi.json`)
    if (!response.ok) {
      throw new Error(`the server answered ${String(response.status)} for its own description`)
    }
    const spec = Buffer.from(await response.text(), 'utf8')
    const ast = await openapiTS(spec)
    mkdirSync(dirname(output), {recursive: true})
    writeFileSync(output, `${banner}${astToString(ast)}`)
    process.stdout.write(`wrote ${output}\n`)
  } finally {
    await server.close()
  }
}

await main()
