import {chmodSync, mkdirSync, readFileSync, writeFileSync} from 'node:fs'
import {dirname, join} from 'node:path'
import {fileURLToPath} from 'node:url'
import {spawnSync} from 'node:child_process'
import process from 'node:process'

const HOOK_NAMES = ['pre-commit']

function gitPath(relativePath: string): string {
  const result = spawnSync('git', ['rev-parse', '--git-path', relativePath], {encoding: 'utf8'})
  if (result.status !== 0) {
    throw new Error(`git rev-parse --git-path ${relativePath} failed: ${result.stderr}`)
  }
  return result.stdout.trim()
}

const templateDir = join(dirname(fileURLToPath(import.meta.url)), 'git-hooks')

for (const hookName of HOOK_NAMES) {
  const templatePath = join(templateDir, hookName)
  const targetPath = gitPath(join('hooks', hookName))
  mkdirSync(dirname(targetPath), {recursive: true})
  writeFileSync(targetPath, readFileSync(templatePath))
  chmodSync(targetPath, 0o755)
  process.stdout.write(`installed ${hookName} hook -> ${targetPath}\n`)
}
