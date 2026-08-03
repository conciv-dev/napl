import {spawnSync} from 'node:child_process'
import {accessSync, constants, readFileSync, realpathSync} from 'node:fs'
import {createRequire} from 'node:module'
import {delimiter, join} from 'node:path'
import process from 'node:process'

const repoRoot = process.cwd()

interface DiscoveryResult {
  code: number
  output: string
}

const combinedOutput = (stdout: string | null, stderr: string | null): string => `${stdout ?? ''}${stderr ?? ''}`

const runNaplStatus = (cwd: string): DiscoveryResult => {
  const proc = spawnSync('napl', ['status'], {cwd, encoding: 'utf8'})
  return {code: proc.status ?? 1, output: combinedOutput(proc.stdout, proc.stderr)}
}

const resolveOnPath = (name: string): string | null => {
  const pathEnv = process.env.PATH ?? ''
  const exts = process.platform === 'win32' ? (process.env.PATHEXT ?? '.EXE;.CMD;.BAT').split(';') : ['']
  for (const dir of pathEnv.split(delimiter)) {
    if (dir === '') continue
    for (const ext of exts) {
      const candidate = join(dir, `${name}${ext}`)
      try {
        accessSync(candidate, constants.X_OK)
        return candidate
      } catch {
        continue
      }
    }
  }
  return null
}

const isNativeBinary = (bytes: Buffer): boolean => {
  if (bytes.length < 4) return false
  const [b0, b1, b2, b3] = bytes
  if (b0 === 0xcf && b1 === 0xfa && b2 === 0xed && b3 === 0xfe) return true
  if (b0 === 0xce && b1 === 0xfa && b2 === 0xed && b3 === 0xfe) return true
  if (b0 === 0xfe && b1 === 0xed && b2 === 0xfa && (b3 === 0xce || b3 === 0xcf)) return true
  if (b0 === 0xca && b1 === 0xfe && b2 === 0xba && b3 === 0xbe) return true
  if (b0 === 0x7f && b1 === 0x45 && b2 === 0x4c && b3 === 0x46) return true
  if (b0 === 0x4d && b1 === 0x5a) return true
  return false
}

const platformBinarySuffix = (): string | null => {
  const {platform, arch} = process
  if (platform === 'darwin' && arch === 'arm64') return 'darwin-arm64'
  if (platform === 'darwin' && arch === 'x64') return 'darwin-x64'
  if (platform === 'linux' && arch === 'x64') return 'linux-x64-gnu'
  if (platform === 'linux' && arch === 'arm64') return 'linux-arm64-gnu'
  if (platform === 'win32' && arch === 'x64') return 'win32-x64'
  return null
}

const followShim = (shimPath: string): string => {
  const suffix = platformBinarySuffix()
  if (suffix === null) {
    throw new Error(`napl shim ${shimPath} has no prebuilt binary for ${process.platform}-${process.arch}`)
  }
  const binaryName = process.platform === 'win32' ? 'napl.exe' : 'napl'
  let resolved: string
  try {
    resolved = createRequire(shimPath).resolve(`@napl-lang/binary-${suffix}/${binaryName}`)
  } catch (error) {
    throw new Error(
      `napl shim ${shimPath} could not resolve @napl-lang/binary-${suffix}/${binaryName}: ${(error as Error).message}`,
      {cause: error},
    )
  }
  const real = realpathSync(resolved)
  const bytes = readFileSync(real)
  if (!isNativeBinary(bytes)) {
    throw new Error(`napl shim target ${real} is not a native executable`)
  }
  return real
}

const resolveNaplBinary = (): string => {
  const entry = resolveOnPath('napl')
  if (entry === null) throw new Error('napl was not found on PATH')
  const real = realpathSync(entry)
  const bytes = readFileSync(real)
  if (isNativeBinary(bytes)) return real
  if (bytes.length >= 2 && bytes[0] === 0x23 && bytes[1] === 0x21) return followShim(real)
  throw new Error(`napl on PATH resolved to ${real}, which is neither a native binary nor a Node shim`)
}

interface HelpRun {
  stdout: string
  output: string
}

const runHelp = (binaryPath: string): HelpRun => {
  const proc = spawnSync(binaryPath, ['--help'], {encoding: 'utf8'})
  const output = combinedOutput(proc.stdout, proc.stderr)
  if (proc.status !== 0) {
    throw new Error(`${binaryPath} --help exited ${proc.status ?? 'without a status'}\n${output}`)
  }
  return {stdout: proc.stdout ?? '', output}
}

interface HelpTable {
  contractVersion?: unknown
  commands?: unknown
}

const parseHelp = (binaryPath: string, help: HelpRun): HelpTable => {
  try {
    return JSON.parse(help.stdout) as HelpTable
  } catch (error) {
    throw new Error(`${binaryPath} --help did not print JSON\n${help.output}`, {cause: error})
  }
}

const verifyBinaryAnswersAsNapl = (): void => {
  const binaryPath = resolveNaplBinary()
  const run = runHelp(binaryPath)
  const help = parseHelp(binaryPath, run)
  if (typeof help.contractVersion !== 'number') {
    throw new Error(
      `${binaryPath} --help printed JSON without a numeric contractVersion, so it is not a napl binary\n${run.output}`,
    )
  }
  if (!Array.isArray(help.commands) || help.commands.length === 0) {
    throw new Error(`${binaryPath} --help printed no command table, so it is not a napl binary\n${run.output}`)
  }
}

const failures: string[] = []

const check = (name: string, run: () => void): void => {
  try {
    run()
    console.log(`PASS ${name}`)
  } catch (error) {
    failures.push(name)
    console.log(`FAIL ${name}: ${(error as Error).message}`)
  }
}

const expect = (condition: boolean, detail: string): void => {
  if (!condition) throw new Error(detail)
}

const assertCleanDiscovery = (label: string, cwd: string): void => {
  const {code, output} = runNaplStatus(cwd)
  expect(code === 0, `${label}: napl status exited ${code}\n${output}`)
  expect(!/duplicate module/i.test(output), `${label}: napl status reports a duplicate module\n${output}`)
  expect(!/^napl:/m.test(output), `${label}: napl status printed a "napl:" error line\n${output}`)
}

check('napl on PATH resolves to a binary that answers as napl', () => {
  verifyBinaryAnswersAsNapl()
})

if (failures.length > 0) {
  console.error(`${failures.length} napl-discovery test(s) failed`)
  process.exitCode = 1
} else {
  check('napl module discovery from the repo root succeeds without a collision', () => {
    assertCleanDiscovery('repo root', repoRoot)
  })

  check('napl module discovery from a module crate succeeds without a collision', () => {
    assertCleanDiscovery('crates/napl', join(repoRoot, 'crates', 'napl'))
  })

  if (failures.length > 0) {
    console.error(`${failures.length} napl-discovery test(s) failed`)
    process.exitCode = 1
  } else {
    console.log('all napl-discovery tests passed')
  }
}
