export interface ProgressRegistry {
  readonly version: number
  readonly bits: Readonly<Record<string, number>>
}

export function buildIndexToId(registry: ProgressRegistry): ReadonlyMap<number, string> {
  const reverse = new Map<number, string>()
  for (const [id, index] of Object.entries(registry.bits)) {
    reverse.set(index, id)
  }
  return reverse
}
