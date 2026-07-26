export interface AppendOnlyRegistry {
  version: number
  bits: Record<string, number>
}

export type CheckMode = 'ci' | 'local'

export interface CheckResult {
  ok: boolean
  failedClosed: boolean
  skipped: boolean
  errors: string[]
}

export interface CheckInput {
  current: AppendOnlyRegistry
  trustedBase: AppendOnlyRegistry | null
  headBase: AppendOnlyRegistry | null
  registryDirty: boolean
  mode: CheckMode
}

const isPlainRecord = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value)

export function parseRegistry(raw: string): AppendOnlyRegistry {
  const parsed: unknown = JSON.parse(raw)
  if (!isPlainRecord(parsed)) throw new Error('registry is not an object')
  if (parsed.version !== 1) throw new Error('registry version must be 1')
  if (!isPlainRecord(parsed.bits)) throw new Error('registry bits is not an object')
  const bits: Record<string, number> = {}
  for (const [id, index] of Object.entries(parsed.bits)) {
    if (typeof index !== 'number' || !Number.isInteger(index) || index < 0) {
      throw new Error(`registry index for ${id} must be a non-negative integer`)
    }
    bits[id] = index
  }
  return {version: parsed.version, bits}
}

export function validateContiguous(registry: AppendOnlyRegistry): string[] {
  const errors: string[] = []
  const entries = Object.entries(registry.bits)
  const indices = entries.map(([, index]) => index)
  const unique = new Set(indices)
  if (unique.size !== indices.length) errors.push('registry indices are not unique')
  const sorted = indices.toSorted((a, b) => a - b)
  for (let i = 0; i < sorted.length; i += 1) {
    if (sorted[i] !== i) {
      errors.push(`registry indices are not contiguous from 0 (expected ${i}, found ${sorted[i]})`)
      break
    }
  }
  return errors
}

export function compareAppendOnly(base: AppendOnlyRegistry, current: AppendOnlyRegistry): string[] {
  const errors: string[] = []
  for (const [id, baseIndex] of Object.entries(base.bits)) {
    const currentIndex = current.bits[id]
    if (currentIndex === undefined) {
      errors.push(`base id ${id} is missing from current registry`)
      continue
    }
    if (currentIndex !== baseIndex) {
      errors.push(`base id ${id} moved from index ${baseIndex} to ${currentIndex}`)
    }
  }
  const baseMax = Object.values(base.bits).reduce((max, index) => Math.max(max, index), -1)
  for (const [id, index] of Object.entries(current.bits)) {
    if (id in base.bits) continue
    if (index <= baseMax) {
      errors.push(`new id ${id} occupies index ${index} at or below the base maximum ${baseMax}`)
    }
  }
  errors.push(...validateContiguous(current))
  return errors
}

export function checkRegistryAppendOnly(input: CheckInput): CheckResult {
  const {current, trustedBase, headBase, registryDirty, mode} = input
  if (mode === 'ci') {
    if (trustedBase === null) {
      return {
        ok: false,
        failedClosed: true,
        skipped: false,
        errors: ['no trusted base resolved; refusing to pass append-only check vacuously in CI mode'],
      }
    }
    const errors = compareAppendOnly(trustedBase, current)
    return {ok: errors.length === 0, failedClosed: false, skipped: false, errors}
  }
  const base = trustedBase ?? (registryDirty ? headBase : null)
  if (base === null) {
    return {ok: true, failedClosed: false, skipped: true, errors: []}
  }
  const errors = compareAppendOnly(base, current)
  return {ok: errors.length === 0, failedClosed: false, skipped: false, errors}
}
