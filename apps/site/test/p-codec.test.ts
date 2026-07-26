import {describe, expect, it} from 'vitest'
import {base64UrlDecode, base64UrlEncode} from '../src/lib/state-codecs/base64url'
import {decodeProgress, encodeProgress, MAX_TOKEN_LENGTH} from '../src/lib/state-codecs/p-codec'
import type {ProgressRegistry} from '../src/lib/state-codecs/registry'

const registry: ProgressRegistry = {
  version: 1,
  bits: {'what-is-a-prompt': 0, frontmatter: 1, 'name-your-module': 2, 'the-body-is-the-spec': 3},
}

describe('base64url byte codec', () => {
  it('encodes byte 0x01 to "AQ"', () => {
    expect(base64UrlEncode(new Uint8Array([0x01]))).toBe('AQ')
  })

  it('encodes byte 0x0f to "Dw"', () => {
    expect(base64UrlEncode(new Uint8Array([0x0f]))).toBe('Dw')
  })

  it('encodes byte 0x0a to "Cg"', () => {
    expect(base64UrlEncode(new Uint8Array([0x0a]))).toBe('Cg')
  })

  it('encodes byte 0x04 to "BA"', () => {
    expect(base64UrlEncode(new Uint8Array([0x04]))).toBe('BA')
  })

  it('encodes the empty byte array to the empty string', () => {
    expect(base64UrlEncode(new Uint8Array(0))).toBe('')
  })

  it('round-trips a decoded token back to bytes', () => {
    const decoded = base64UrlDecode('AQ')
    expect(decoded).not.toBeNull()
    expect([...(decoded ?? new Uint8Array())]).toEqual([0x01])
  })

  it('rejects a token whose length is one more than a multiple of four', () => {
    expect(base64UrlDecode('A')).toBeNull()
  })

  it('rejects a token containing a non-alphabet character', () => {
    expect(base64UrlDecode('@@')).toBeNull()
  })
})

describe('progress param encode', () => {
  it('encodes empty progress to "1.."', () => {
    expect(encodeProgress({completed: [], solved: []}, registry)).toBe('1..')
  })

  it('encodes a single completed lesson at bit 0 to "1.AQ."', () => {
    expect(encodeProgress({completed: ['what-is-a-prompt'], solved: []}, registry)).toBe('1.AQ.')
  })

  it('encodes a single solved lesson at bit 0 to "1..AQ"', () => {
    expect(encodeProgress({completed: [], solved: ['what-is-a-prompt']}, registry)).toBe('1..AQ')
  })

  it('encodes all four lessons completed to "1.Dw."', () => {
    const completed = ['what-is-a-prompt', 'frontmatter', 'name-your-module', 'the-body-is-the-spec']
    expect(encodeProgress({completed, solved: []}, registry)).toBe('1.Dw.')
  })

  it('encodes mixed independent completed and solved bitfields to "1.Cg.BA"', () => {
    const completed = ['frontmatter', 'the-body-is-the-spec']
    const solved = ['name-your-module']
    expect(encodeProgress({completed, solved}, registry)).toBe('1.Cg.BA')
  })

  it('drops lesson ids absent from the registry', () => {
    expect(encodeProgress({completed: ['what-is-a-prompt', 'ghost-lesson'], solved: []}, registry)).toBe('1.AQ.')
  })

  it('keeps completed and solved as independent bitfields', () => {
    const completedOnly = encodeProgress({completed: ['what-is-a-prompt'], solved: []}, registry)
    const solvedOnly = encodeProgress({completed: [], solved: ['what-is-a-prompt']}, registry)
    expect(completedOnly).toBe('1.AQ.')
    expect(solvedOnly).toBe('1..AQ')
  })
})

describe('progress param decode', () => {
  it('round-trips the mixed progress from "1.Cg.BA"', () => {
    const decoded = decodeProgress('1.Cg.BA', registry)
    expect([...decoded.completed].toSorted()).toEqual(['frontmatter', 'the-body-is-the-spec'])
    expect([...decoded.solved].toSorted()).toEqual(['name-your-module'])
  })

  it('decodes empty "1.." to empty sets', () => {
    const decoded = decodeProgress('1..', registry)
    expect(decoded.completed.size).toBe(0)
    expect(decoded.solved.size).toBe(0)
  })

  it('degrades an unsupported version "2.AQ." to empty progress', () => {
    const decoded = decodeProgress('2.AQ.', registry)
    expect(decoded.completed.size).toBe(0)
    expect(decoded.solved.size).toBe(0)
  })

  it('degrades a wrong segment count "1.AQ" to empty progress', () => {
    const decoded = decodeProgress('1.AQ', registry)
    expect(decoded.completed.size).toBe(0)
    expect(decoded.solved.size).toBe(0)
  })

  it('degrades an invalid base64 character "1.@@.AQ" to empty progress', () => {
    const decoded = decodeProgress('1.@@.AQ', registry)
    expect(decoded.completed.size).toBe(0)
    expect(decoded.solved.size).toBe(0)
  })

  it('degrades an invalid base64 length "1.A.AQ" to empty progress', () => {
    const decoded = decodeProgress('1.A.AQ', registry)
    expect(decoded.completed.size).toBe(0)
    expect(decoded.solved.size).toBe(0)
  })

  it('degrades the empty string to empty progress', () => {
    const decoded = decodeProgress('', registry)
    expect(decoded.completed.size).toBe(0)
    expect(decoded.solved.size).toBe(0)
  })
})

describe('progress param decode token cap', () => {
  it('rejects an oversized completed token by degrading to empty progress', () => {
    const oversized = 'A'.repeat(MAX_TOKEN_LENGTH + 4)
    const decoded = decodeProgress(`1.${oversized}.`, registry)
    expect(decoded.completed.size).toBe(0)
    expect(decoded.solved.size).toBe(0)
    expect(decoded.completedCarry.length).toBe(0)
  })

  it('rejects an oversized solved token by degrading to empty progress', () => {
    const oversized = 'A'.repeat(MAX_TOKEN_LENGTH + 4)
    const decoded = decodeProgress(`1..${oversized}`, registry)
    expect(decoded.completed.size).toBe(0)
    expect(decoded.solved.size).toBe(0)
    expect(decoded.solvedCarry.length).toBe(0)
  })

  it('accepts a boundary-size token at exactly the maximum length', () => {
    const boundary = 'A'.repeat(MAX_TOKEN_LENGTH)
    const decoded = decodeProgress(`1.${boundary}.`, registry)
    expect(decoded.completedCarry.length).toBeGreaterThan(0)
    expect(decoded.completed.size).toBe(0)
  })
})

describe('progress carry across lesson removal', () => {
  it('surfaces only known ids while retaining unknown high bits as carry', () => {
    const decoded = decodeProgress('1.CAQ.', registry)
    expect([...decoded.completed]).toEqual(['the-body-is-the-spec'])
    expect([...decoded.completedCarry]).toEqual([0x08, 0x04])
    expect(decoded.solved.size).toBe(0)
  })

  it('re-encodes an unknown high bit to the exact original segments', () => {
    const decoded = decodeProgress('1.CAQ.', registry)
    expect(encodeProgress(decoded, registry)).toBe('1.CAQ.')
  })

  it('touches only known-lesson bits on a completion-edge write and keeps the carried bit', () => {
    const decoded = decodeProgress('1.CAQ.', registry)
    const next = {
      completed: new Set([...decoded.completed, 'what-is-a-prompt']),
      solved: decoded.solved,
      completedCarry: decoded.completedCarry,
      solvedCarry: decoded.solvedCarry,
    }
    expect(encodeProgress(next, registry)).toBe('1.CQQ.')
    const round = decodeProgress('1.CQQ.', registry)
    expect([...round.completed].toSorted()).toEqual(['the-body-is-the-spec', 'what-is-a-prompt'])
    expect([...round.completedCarry]).toEqual([0x09, 0x04])
  })
})
