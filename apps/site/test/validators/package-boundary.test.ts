import {readFileSync, readdirSync} from 'node:fs'
import {dirname, join, relative, resolve} from 'node:path'
import {describe, expect, it} from 'vitest'

const siteRoot = resolve(import.meta.dirname, '../..')
const SCANNED_DIRS = ['src', 'scripts']
const SOURCE_EXTENSIONS = ['.ts', '.tsx']

const ALLOWLISTED_FILES: ReadonlySet<string> = new Set([
  'scripts/cross-package-reads-pending-napl-q-s2.ts',
  'scripts/generate-reference.ts',
])

const FS_ACCESS =
  /(from\s+['"]node:fs(\/promises)?['"]|require\(['"](node:)?fs['"]\)|\b(readFile|readFileSync|readdir|readdirSync|writeFile|writeFileSync|existsSync|statSync|rm|mkdir|copyFile|createReadStream|opendirSync|globSync|realpathSync)\s*\()/

const STRING_LITERAL = /'([^'\n]*)'|"([^"\n]*)"|`([^`$\n]*)`/g

const FOREIGN_SEGMENTS = ['crates/', '/.napl/', 'examples/']

const sourceFiles = (dir: string, out: string[] = []): string[] => {
  let entries
  try {
    entries = readdirSync(dir, {withFileTypes: true})
  } catch {
    return out
  }
  for (const entry of entries) {
    if (entry.name === 'node_modules') continue
    const full = join(dir, entry.name)
    if (entry.isDirectory()) sourceFiles(full, out)
    else if (SOURCE_EXTENSIONS.some((ext) => entry.name.endsWith(ext))) out.push(full)
  }
  return out
}

const literalsIn = (source: string): string[] => {
  const found: string[] = []
  for (const match of source.matchAll(STRING_LITERAL)) {
    const value = match[1] ?? match[2] ?? match[3]
    if (value !== undefined && value.length > 0) found.push(value)
  }
  return found
}

const escapesPackage = (file: string, literal: string): boolean => {
  if (FOREIGN_SEGMENTS.some((segment) => literal.includes(segment))) return true
  if (/^\/[^/]+\//.test(literal)) return !literal.startsWith(siteRoot)
  if (!literal.startsWith('..')) return false
  const resolved = resolve(dirname(file), literal)
  return relative(siteRoot, resolved).startsWith('..')
}

describe('the site never reads across its own package boundary', () => {
  const files = SCANNED_DIRS.flatMap((dir) => sourceFiles(join(siteRoot, dir)))

  it('scans the site source it claims to scan', () => {
    expect(files.length).toBeGreaterThan(50)
  })

  it('keeps every filesystem path inside apps/site', () => {
    const violations: string[] = []
    for (const file of files) {
      const rel = relative(siteRoot, file)
      if (ALLOWLISTED_FILES.has(rel)) continue
      const source = readFileSync(file, 'utf8')
      if (!FS_ACCESS.test(source)) continue
      for (const literal of literalsIn(source)) {
        if (escapesPackage(file, literal)) violations.push(`${rel} :: ${literal}`)
      }
    }
    expect(violations).toStrictEqual([])
  })

  it('allowlists only paths that still exist and still escape', () => {
    for (const rel of ALLOWLISTED_FILES) {
      const file = join(siteRoot, rel)
      const literals = literalsIn(readFileSync(file, 'utf8'))
      expect(literals.some((literal) => escapesPackage(file, literal))).toBe(true)
    }
  })
})
