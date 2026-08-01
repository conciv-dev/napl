import {spawn, type ChildProcessByStdio} from 'node:child_process'
import process from 'node:process'
import type {Readable} from 'node:stream'

import {resolveNaplBinary} from './binary.ts'

type ServeChild = ChildProcessByStdio<null, Readable, Readable>

export type Announcement = {
  readonly port: number
  readonly workspace: string
}

export type ServeProcess = {
  readonly announcement: Announcement
  readonly baseUrl: string
  readonly pid: number
  readonly close: () => Promise<void>
}

export type ServeOptions = {
  readonly cwd: string
  readonly binary?: string
  readonly port?: number
}

const isAnnouncement = (value: unknown): value is Announcement => {
  if (typeof value !== 'object' || value === null) return false
  const fields: Record<string, unknown> = {...value}
  return typeof fields.port === 'number' && typeof fields.workspace === 'string'
}

const firstLine = (child: ServeChild): Promise<string> =>
  new Promise((resolve, reject) => {
    let buffered = ''
    let stderr = ''
    const onData = (chunk: Buffer): void => {
      buffered += chunk.toString('utf8')
      const end = buffered.indexOf('\n')
      if (end === -1) return
      child.stdout.off('data', onData)
      resolve(buffered.slice(0, end))
    }
    child.stdout.on('data', onData)
    child.stderr.on('data', (chunk: Buffer) => {
      stderr += chunk.toString('utf8')
    })
    child.once('error', reject)
    child.once('exit', (code) => {
      reject(new Error(`napl serve exited with ${String(code)} before announcing itself: ${stderr.trim()}`))
    })
  })

const reap = (child: ServeChild): Promise<void> =>
  new Promise((resolve) => {
    if (child.exitCode !== null || child.signalCode !== null) {
      resolve()
      return
    }
    child.once('exit', () => {
      resolve()
    })
    child.kill('SIGTERM')
  })

export const startNaplServe = async (options: ServeOptions): Promise<ServeProcess> => {
  const binary = options.binary ?? resolveNaplBinary(options.cwd)
  const port = options.port ?? 0
  const child = spawn(binary, ['serve', '--port', String(port)], {
    cwd: options.cwd,
    stdio: ['ignore', 'pipe', 'pipe'],
    env: process.env,
  })
  const line = await firstLine(child)
  const parsed: unknown = JSON.parse(line)
  if (!isAnnouncement(parsed)) {
    await reap(child)
    throw new Error(`napl serve announced something unreadable: ${line}`)
  }
  return {
    announcement: parsed,
    baseUrl: `http://127.0.0.1:${String(parsed.port)}`,
    pid: child.pid ?? 0,
    close: () => reap(child),
  }
}
