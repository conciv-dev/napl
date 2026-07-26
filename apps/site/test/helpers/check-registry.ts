import {execFileSync} from 'node:child_process'
import {readFileSync} from 'node:fs'
import {dirname, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'
import {
  type AppendOnlyRegistry,
  type CheckMode,
  checkRegistryAppendOnly,
  parseRegistry,
} from '../../src/lib/state-codecs/registry-check.ts'

const REGISTRY_PATH = 'apps/site/content/tutorial/registry.json'

const scriptDir = dirname(fileURLToPath(import.meta.url))
const repoRoot = resolve(scriptDir, '../../../..')

const git = (args: string[]): string | null => {
  try {
    return execFileSync('git', args, {cwd: repoRoot, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore']})
  } catch {
    return null
  }
}

const registryAtRef = (ref: string): AppendOnlyRegistry | null => {
  const raw = git(['show', `${ref}:${REGISTRY_PATH}`])
  if (raw === null) return null
  try {
    return parseRegistry(raw)
  } catch {
    return null
  }
}

const resolveTrustedBase = (explicitSha: string | undefined): AppendOnlyRegistry | null => {
  if (explicitSha !== undefined && explicitSha.length > 0) {
    return registryAtRef(explicitSha)
  }
  const mergeBase = git(['merge-base', 'HEAD', 'origin/main'])
  if (mergeBase === null) return null
  return registryAtRef(mergeBase.trim())
}

const readCurrent = (): AppendOnlyRegistry => {
  const raw = readFileSync(resolve(repoRoot, REGISTRY_PATH), 'utf8')
  return parseRegistry(raw)
}

const isRegistryDirty = (): boolean => {
  const status = git(['status', '--porcelain', '--', REGISTRY_PATH])
  return status !== null && status.trim().length > 0
}

export interface RegistryCheckReport {
  ok: boolean
  skipped: boolean
  summary: string
  errors: string[]
}

export const checkRegistry = (explicitShaArg?: string): RegistryCheckReport => {
  const mode: CheckMode = process.env.CI ? 'ci' : 'local'
  const explicitSha = explicitShaArg ?? process.env.REGISTRY_BASE_SHA
  const current = readCurrent()
  const trustedBase = resolveTrustedBase(explicitSha)
  const headBase = registryAtRef('HEAD')
  const registryDirty = isRegistryDirty()
  const result = checkRegistryAppendOnly({current, trustedBase, headBase, registryDirty, mode})
  if (result.skipped) {
    return {
      ok: true,
      skipped: true,
      summary: 'registry append-only check skipped: no base available (local mode)',
      errors: [],
    }
  }
  if (result.ok) {
    return {ok: true, skipped: false, summary: `registry append-only check passed (${mode} mode)`, errors: []}
  }
  return {
    ok: false,
    skipped: false,
    summary: `registry append-only check FAILED (${mode} mode)`,
    errors: result.errors,
  }
}
