import {spawn, type ChildProcess} from 'node:child_process'
import {createServer} from 'node:net'
import {fileURLToPath} from 'node:url'
import {dirname, resolve} from 'node:path'
import type {TestProject} from 'vitest/node'

declare module 'vitest' {
  interface ProvidedContext {
    e2eOrigin: string
  }
}

const siteRoot = resolve(dirname(fileURLToPath(import.meta.url)), '../..')

const freePort = (): Promise<number> =>
  new Promise((resolvePort, reject) => {
    const probe = createServer()
    probe.once('error', reject)
    probe.listen(0, '127.0.0.1', () => {
      const address = probe.address()
      if (address === null || typeof address === 'string') {
        probe.close(() => reject(new Error('could not resolve a free port for the e2e dev server')))
        return
      }
      const {port} = address
      probe.close(() => resolvePort(port))
    })
  })

const siteMarker = '<title>NAPL:'

type Exit = {code: number | null; signal: NodeJS.Signals | null}

const waitForReady = async (
  url: string,
  timeoutMs: number,
  getExit: () => Exit | null,
  getRecentOutput: () => string,
): Promise<void> => {
  const deadline = Date.now() + timeoutMs
  while (Date.now() < deadline) {
    const exit = getExit()
    if (exit !== null) {
      throw new Error(
        `e2e dev server exited before readiness (code ${exit.code}, signal ${exit.signal}). Recent output:\n${getRecentOutput()}`,
      )
    }
    try {
      const response = await fetch(url, {redirect: 'manual'})
      if (response.status < 500) {
        const body = await response.text()
        if (body.includes(siteMarker)) return
      }
    } catch {}
    await new Promise((r) => setTimeout(r, 500))
  }
  throw new Error(`dev server did not become ready at ${url}`)
}

export default async function setup(project: TestProject): Promise<() => Promise<void>> {
  const port = await freePort()
  const origin = `http://127.0.0.1:${port}`
  const server: ChildProcess = spawn(
    'pnpm',
    ['exec', 'vite', 'dev', '--port', String(port), '--strictPort', '--host', '127.0.0.1'],
    {cwd: siteRoot, detached: true, stdio: ['ignore', 'pipe', 'pipe']},
  )

  const recent: string[] = []
  const record = (chunk: Buffer): void => {
    for (const line of chunk.toString().split('\n')) {
      if (line.trim() === '') continue
      recent.push(line)
      if (recent.length > 20) recent.shift()
    }
  }
  server.stdout?.on('data', record)
  server.stderr?.on('data', record)

  let exit: Exit | null = null
  server.once('exit', (code, signal) => {
    exit = {code, signal}
  })

  await waitForReady(
    `${origin}/`,
    90_000,
    () => exit,
    () => recent.join('\n'),
  )
  project.provide('e2eOrigin', origin)
  return async () => {
    if (server.pid) {
      try {
        process.kill(-server.pid, 'SIGTERM')
      } catch {
        server.kill('SIGTERM')
      }
    }
  }
}
