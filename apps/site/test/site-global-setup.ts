import {spawnSync} from 'node:child_process'
import {resolve} from 'node:path'

const siteRoot = resolve(import.meta.dirname, '..')

const run = (label: string, command: string, args: string[]): void => {
  const proc = spawnSync(command, args, {cwd: siteRoot, stdio: 'inherit', env: process.env})
  if (proc.status !== 0) {
    throw new Error(`${label} failed (exit ${proc.status ?? 'signal ' + String(proc.signal)})`)
  }
}

export default function setup(): void {
  run('fumadocs-mdx generation', 'pnpm', ['exec', 'fumadocs-mdx'])
  run('site build', 'pnpm', ['exec', 'vite', 'build'])
}
