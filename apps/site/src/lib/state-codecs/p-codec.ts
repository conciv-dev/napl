import {base64UrlDecode, base64UrlEncode} from './base64url'
import {buildIndexToId, type ProgressRegistry} from './registry'

export const P_VERSION = 1

const P_VERSION_TOKEN = String(P_VERSION)

export const MAX_PROGRESS_BITS = 1024

const MAX_CARRY_BYTES = MAX_PROGRESS_BITS >> 3

export const MAX_TOKEN_LENGTH = Math.ceil((MAX_CARRY_BYTES * 4) / 3)

export interface Progress {
  readonly completed: ReadonlySet<string>
  readonly solved: ReadonlySet<string>
  readonly completedCarry: Uint8Array
  readonly solvedCarry: Uint8Array
}

export interface ProgressInput {
  readonly completed: Iterable<string>
  readonly solved: Iterable<string>
  readonly completedCarry?: Uint8Array
  readonly solvedCarry?: Uint8Array
}

const emptyProgress = (): Progress => ({
  completed: new Set(),
  solved: new Set(),
  completedCarry: new Uint8Array(0),
  solvedCarry: new Uint8Array(0),
})

const knownIndices = (registry: ProgressRegistry): number[] => Object.values(registry.bits)

const collectSetIndices = (ids: Iterable<string>, registry: ProgressRegistry): number[] => {
  const indices: number[] = []
  for (const id of ids) {
    const index = registry.bits[id]
    if (typeof index !== 'number' || index < 0 || !Number.isInteger(index)) continue
    indices.push(index)
  }
  return indices
}

const encodeBitfield = (
  ids: Iterable<string>,
  carry: Uint8Array | undefined,
  registry: ProgressRegistry,
): Uint8Array => {
  const setIndices = collectSetIndices(ids, registry)
  const carryBytes = carry ?? new Uint8Array(0)
  const maxSetIndex = setIndices.reduce((max, index) => Math.max(max, index), -1)
  const setLength = maxSetIndex < 0 ? 0 : (maxSetIndex >> 3) + 1
  const bytes = new Uint8Array(Math.max(carryBytes.length, setLength))
  bytes.set(carryBytes)
  for (const index of knownIndices(registry)) {
    const byteIndex = index >> 3
    if (byteIndex >= bytes.length) continue
    bytes[byteIndex] = (bytes[byteIndex] ?? 0) & ~(1 << (index & 0b111))
  }
  for (const index of setIndices) {
    const byteIndex = index >> 3
    bytes[byteIndex] = (bytes[byteIndex] ?? 0) | (1 << (index & 0b111))
  }
  let end = bytes.length
  while (end > 0 && (bytes[end - 1] ?? 0) === 0) end -= 1
  return bytes.slice(0, end)
}

const decodeBitfield = (bytes: Uint8Array, indexToId: ReadonlyMap<number, string>): Set<string> => {
  const ids = new Set<string>()
  for (let byteIndex = 0; byteIndex < bytes.length; byteIndex += 1) {
    const byte = bytes[byteIndex] ?? 0
    for (let bit = 0; bit < 8; bit += 1) {
      if ((byte & (1 << bit)) === 0) continue
      const id = indexToId.get(byteIndex * 8 + bit)
      if (id !== undefined) ids.add(id)
    }
  }
  return ids
}

export function encodeProgress(input: ProgressInput, registry: ProgressRegistry): string {
  const completed = base64UrlEncode(encodeBitfield(input.completed, input.completedCarry, registry))
  const solved = base64UrlEncode(encodeBitfield(input.solved, input.solvedCarry, registry))
  return `${P_VERSION_TOKEN}.${completed}.${solved}`
}

export function decodeProgress(param: string, registry: ProgressRegistry): Progress {
  const parts = param.split('.')
  if (parts.length !== 3) return emptyProgress()
  const [version, completedToken, solvedToken] = parts
  if (version !== P_VERSION_TOKEN) return emptyProgress()
  const completed = completedToken ?? ''
  const solved = solvedToken ?? ''
  if (completed.length > MAX_TOKEN_LENGTH || solved.length > MAX_TOKEN_LENGTH) return emptyProgress()
  const completedBytes = base64UrlDecode(completed)
  const solvedBytes = base64UrlDecode(solved)
  if (completedBytes === null || solvedBytes === null) return emptyProgress()
  const indexToId = buildIndexToId(registry)
  return {
    completed: decodeBitfield(completedBytes, indexToId),
    solved: decodeBitfield(solvedBytes, indexToId),
    completedCarry: completedBytes,
    solvedCarry: solvedBytes,
  }
}
