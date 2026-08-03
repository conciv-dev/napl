import {createRequire} from 'node:module'
import {fileURLToPath} from 'node:url'
import {accessSync, constants} from 'node:fs'
import {dirname, join} from 'node:path'
import process from 'node:process'

const resolveHere = (): string => {
  try {
    return dirname(fileURLToPath(import.meta.url))
  } catch {
    return process.cwd()
  }
}

const BINARY_NAME = process.platform === 'win32' ? 'napl.exe' : 'napl'

const PLATFORM_PACKAGES: Record<string, string> = {
  'darwin-arm64': '@napl-lang/binary-darwin-arm64',
  'darwin-x64': '@napl-lang/binary-darwin-x64',
  'linux-arm64': '@napl-lang/binary-linux-arm64-gnu',
  'linux-x64': '@napl-lang/binary-linux-x64-gnu',
  'win32-x64': '@napl-lang/binary-win32-x64',
}

const isExecutable = (path: string): boolean => {
  try {
    accessSync(path, constants.X_OK)
    return true
  } catch {
    return false
  }
}

const ancestors = (from: string): string[] => {
  const seen: string[] = []
  let cursor = from
  while (true) {
    seen.push(cursor)
    const parent = dirname(cursor)
    if (parent === cursor) return seen
    cursor = parent
  }
}

const buildOutput = (from: string): string | null => {
  const searched = [...ancestors(resolveHere()), ...ancestors(from)]
  for (const ancestor of searched) {
    for (const profile of ['release', 'debug']) {
      const candidate = join(ancestor, 'target', profile, BINARY_NAME)
      if (isExecutable(candidate)) return candidate
    }
  }
  return null
}

const published = (): string | null => {
  const packageName = PLATFORM_PACKAGES[`${process.platform}-${process.arch}`]
  if (packageName === undefined) return null
  try {
    return createRequire(import.meta.url).resolve(`${packageName}/${BINARY_NAME}`)
  } catch {
    return null
  }
}

export const resolveNaplBinary = (from: string): string => {
  const explicit = process.env.NAPL_BIN
  if (explicit !== undefined && explicit.length > 0) return explicit
  const built = buildOutput(from)
  if (built !== null) return built
  const shipped = published()
  if (shipped !== null) return shipped
  throw new Error(
    `no napl binary found: set NAPL_BIN, build one into target/debug, or install the platform package for ${process.platform}-${process.arch}`,
  )
}
