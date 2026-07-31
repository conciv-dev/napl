import {execFile} from 'node:child_process'
import {resolve} from 'node:path'
import {promisify} from 'node:util'
import {describe, it} from 'vitest'

const run = promisify(execFile)
const siteRoot = resolve(import.meta.dirname, '../..')
const repoRoot = resolve(siteRoot, '../..')
const generator = resolve(siteRoot, 'scripts/generate-reference.ts')
const naplBin = process.env.NAPL_BIN ?? 'napl'
const MISSING_BINARY =
  `the napl binary could not be run as "${naplBin}". Set NAPL_BIN to an absolute path ` +
  'to a built napl binary, or put napl on PATH. This gate never skips: a fixture regenerated ' +
  'from a binary that cannot run would silently freeze reference.json out of date.'

describe('src/fixtures/reference.json matches what napl q would produce today', () => {
  it('regenerates byte-identical to the committed fixture', async () => {
    try {
      await run('node', ['--experimental-strip-types', generator, '--check'], {cwd: repoRoot})
    } catch (error) {
      const stderr = (error as {stderr?: string}).stderr ?? ''
      if (/ENOENT|could not be run|command not found/i.test(stderr) || !(await naplIsRunnable())) {
        throw new Error(MISSING_BINARY, {cause: error})
      }
      throw new Error(`reference.json is stale.\n\n${stderr}`, {cause: error})
    }
  })
})

async function naplIsRunnable(): Promise<boolean> {
  try {
    await run(naplBin, ['--help'])
    return true
  } catch {
    return false
  }
}
