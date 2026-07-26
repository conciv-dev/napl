export interface SessionStoreSlice {
  dispose(): void
}

export interface SessionStore {
  registerSlice<TSlice extends SessionStoreSlice>(ownerId: string, slice: TSlice): TSlice
  releaseOwner(ownerId: string): void
  dispose(): void
}

export function createSessionStore(): SessionStore {
  const slicesByOwner = new Map<string, Set<SessionStoreSlice>>()

  function registerSlice<TSlice extends SessionStoreSlice>(ownerId: string, slice: TSlice): TSlice {
    let owned = slicesByOwner.get(ownerId)
    if (!owned) {
      owned = new Set<SessionStoreSlice>()
      slicesByOwner.set(ownerId, owned)
    }
    owned.add(slice)
    return slice
  }

  function releaseOwner(ownerId: string): void {
    const owned = slicesByOwner.get(ownerId)
    if (!owned) return
    slicesByOwner.delete(ownerId)
    for (const slice of owned) slice.dispose()
  }

  function dispose(): void {
    for (const ownerId of Array.from(slicesByOwner.keys())) releaseOwner(ownerId)
  }

  return {registerSlice, releaseOwner, dispose}
}
