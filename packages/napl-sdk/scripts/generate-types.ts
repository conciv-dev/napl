import {Buffer} from 'node:buffer'
import {mkdirSync, writeFileSync} from 'node:fs'
import {dirname, join} from 'node:path'
import {fileURLToPath} from 'node:url'
import process from 'node:process'

import openapiTS, {astToString} from 'openapi-typescript'

import {startNaplServe} from '../src/serve-process.ts'

const packageRoot = join(dirname(fileURLToPath(import.meta.url)), '..')
const output = join(packageRoot, 'src', 'generated', 'openapi.ts')

const banner = `/** Generated from a running napl server's own /openapi.json. Do not edit. */

`

const main = async (): Promise<void> => {
  const workspace = process.env.NAPL_WORKSPACE ?? join(packageRoot, '..', '..')
  const server = await startNaplServe({cwd: workspace})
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
