const ALPHABET = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_'

const buildReverse = (): ReadonlyMap<string, number> => {
  const reverse = new Map<string, number>()
  for (let index = 0; index < ALPHABET.length; index += 1) {
    reverse.set(ALPHABET.charAt(index), index)
  }
  return reverse
}

const REVERSE = buildReverse()

export function base64UrlEncode(bytes: Uint8Array): string {
  let out = ''
  for (let i = 0; i < bytes.length; i += 3) {
    const b0 = bytes[i] ?? 0
    const hasB1 = i + 1 < bytes.length
    const hasB2 = i + 2 < bytes.length
    const b1 = hasB1 ? (bytes[i + 1] ?? 0) : 0
    const b2 = hasB2 ? (bytes[i + 2] ?? 0) : 0
    out += ALPHABET.charAt(b0 >> 2)
    out += ALPHABET.charAt(((b0 & 0b11) << 4) | (b1 >> 4))
    if (hasB1) out += ALPHABET.charAt(((b1 & 0b1111) << 2) | (b2 >> 6))
    if (hasB2) out += ALPHABET.charAt(b2 & 0b111111)
  }
  return out
}

export function base64UrlDecode(input: string): Uint8Array | null {
  const length = input.length
  if (length % 4 === 1) return null
  const fullGroups = Math.floor(length / 4)
  const remainder = length - fullGroups * 4
  const outLength = fullGroups * 3 + (remainder === 0 ? 0 : remainder - 1)
  const out = new Uint8Array(outLength)
  let outIndex = 0
  let i = 0
  while (i < length) {
    const chunk = Math.min(4, length - i)
    const c0 = REVERSE.get(input.charAt(i))
    const c1 = REVERSE.get(input.charAt(i + 1))
    if (c0 === undefined || c1 === undefined) return null
    out[outIndex] = (c0 << 2) | (c1 >> 4)
    outIndex += 1
    if (chunk >= 3) {
      const c2 = REVERSE.get(input.charAt(i + 2))
      if (c2 === undefined) return null
      out[outIndex] = ((c1 & 0b1111) << 4) | (c2 >> 2)
      outIndex += 1
      if (chunk === 4) {
        const c3 = REVERSE.get(input.charAt(i + 3))
        if (c3 === undefined) return null
        out[outIndex] = ((c2 & 0b11) << 6) | c3
        outIndex += 1
      }
    }
    i += 4
  }
  return out
}
