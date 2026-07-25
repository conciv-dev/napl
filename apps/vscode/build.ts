import {build} from 'esbuild'
import {dirname, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))

async function bundle(): Promise<void> {
  await build({
    bundle: true,
    platform: 'node',
    target: 'node20',
    format: 'cjs',
    sourcemap: false,
    logLevel: 'info',
    entryPoints: [resolve(here, 'src', 'extension.ts')],
    outfile: resolve(here, 'dist', 'extension.js'),
    external: ['vscode'],
  })
  process.stdout.write('extension bundled to dist/\n')
}

bundle().catch((error: unknown) => {
  process.stderr.write(`${error instanceof Error ? error.stack : String(error)}\n`)
  process.exitCode = 1
})
