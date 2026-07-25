import {describe, expect, it} from 'vitest'
import {
  canonicalizeArgs,
  edgeIdFor,
  hashTree,
  isExcludedPath,
  nearestNode,
  nodeIdFor,
  normalizeTree,
  sha256Hex,
} from '../src/index.ts'

describe('replay hash', () => {
  it('matches known SHA-256 vectors', () => {
    expect(sha256Hex('')).toBe('e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855')
    expect(sha256Hex('abc')).toBe('ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad')
  })

  it('is deterministic and sensitive to input', () => {
    expect(sha256Hex('napl')).toBe(sha256Hex('napl'))
    expect(sha256Hex('napl')).not.toBe(sha256Hex('napl '))
  })
})

describe('normalization', () => {
  it('converts CRLF and lone CR to LF', () => {
    const a = normalizeTree({'a.txt': 'one\r\ntwo\rthree'})
    expect(a['a.txt']?.content).toBe('one\ntwo\nthree')
  })

  it('applies Unicode NFC', () => {
    const decomposed = 'é'
    const composed = 'é'
    expect(hashTree(normalizeTree({'a.txt': decomposed}))).toBe(hashTree(normalizeTree({'a.txt': composed})))
  })

  it('reduces mode to the executable bit', () => {
    const tree = normalizeTree({'run.sh': {content: '#!/bin/sh\n', executable: true}, 'plain.txt': 'x'})
    expect(tree['run.sh']?.mode).toBe('exec')
    expect(tree['plain.txt']?.mode).toBe('file')
  })

  it('excludes transient paths', () => {
    expect(isExcludedPath('target/debug/napl')).toBe(true)
    expect(isExcludedPath('node_modules/left-pad/index.js')).toBe(true)
    expect(isExcludedPath('src/.DS_Store')).toBe(true)
    expect(isExcludedPath('src/main.ts')).toBe(false)
    const tree = normalizeTree({'target/x': 'a', 'src/main.ts': 'b'})
    expect(Object.keys(tree)).toEqual(['src/main.ts'])
  })

  it('makes a repo-relative path canonical', () => {
    const tree = normalizeTree({'./src/main.ts': 'a'})
    expect(Object.keys(tree)).toEqual(['src/main.ts'])
  })

  it('keeps a missing file distinct from an empty file', () => {
    const missing = nodeIdFor({'a.txt': 'x'})
    const empty = nodeIdFor({'a.txt': 'x', 'b.txt': ''})
    expect(missing).not.toBe(empty)
  })
})

describe('argument and edge derivation', () => {
  it('canonicalizes and sorts args, dropping empty module', () => {
    expect(canonicalizeArgs({target: 'typescript'})).toBe('target=typescript')
    expect(canonicalizeArgs({target: 'typescript', module: 'greeting'})).toBe('module=greeting&target=typescript')
    expect(canonicalizeArgs({target: 'typescript', module: ''})).toBe('target=typescript')
  })

  it('derives edgeId from command, args, and pre-command node', () => {
    const pre = nodeIdFor({'a.napl': 'x'})
    const id = edgeIdFor('gen', 'target=typescript', pre)
    expect(id).toBe(edgeIdFor('gen', 'target=typescript', pre))
    expect(id).not.toBe(edgeIdFor('gen-force', 'target=typescript', pre))
  })
})

describe('nearest node', () => {
  it('names the diverging files against the closest recorded node', () => {
    const a = {
      nodeId: nodeIdFor({'a.txt': 'one', 'b.txt': 'two'}),
      tree: normalizeTree({'a.txt': 'one', 'b.txt': 'two'}),
    }
    const b = {
      nodeId: nodeIdFor({'a.txt': 'one', 'b.txt': 'changed'}),
      tree: normalizeTree({'a.txt': 'one', 'b.txt': 'changed'}),
    }
    const result = nearestNode(normalizeTree({'a.txt': 'one', 'b.txt': 'edited-by-learner'}), [a, b])
    expect(result.divergingFiles).toEqual(['b.txt'])
  })
})
