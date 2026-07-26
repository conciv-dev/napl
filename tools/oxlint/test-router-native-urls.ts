import {execFileSync} from 'node:child_process'
import {mkdirSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import process from 'node:process'
import {isRouterNativeUrlsInScope} from './napl-rules.js'

const LOCATION_WRITE_MESSAGE =
  'Do not write to window.location. Route every URL change through the router navigate API (replace, resetScroll false, hashScrollIntoView false).'
const HISTORY_MUTATION_MESSAGE =
  'Do not call history.pushState or history.replaceState. Route every URL change through the router navigate API.'
const HISTORY_ACCESS_MESSAGE = 'Do not access window.history. Route every URL change through the router navigate API.'

const repoRoot = process.cwd()
const oxlintBin = join(repoRoot, 'node_modules', '.bin', 'oxlint')
const pluginPath = join(repoRoot, 'tools', 'oxlint', 'napl-rules.js')
const workDir = mkdtempSync(join(tmpdir(), 'router-native-urls-'))
const configPath = join(workDir, 'config.json')

const IN_SCOPE_SITE = 'apps/site/src'
const IN_SCOPE_PACKAGE = 'packages/napl-editor/src'
const OUT_OF_SCOPE = 'src'

writeFileSync(
  configPath,
  JSON.stringify({
    jsPlugins: [{name: 'napl', specifier: pluginPath}],
    categories: {correctness: 'off'},
    rules: {'napl/router-native-urls': 'error'},
  }),
)

let counter = 0

function runOxlint(paths: readonly string[], cwd = repoRoot): string {
  try {
    return execFileSync(oxlintBin, ['--config', configPath, ...paths], {
      cwd,
      encoding: 'utf8',
    })
  } catch (error) {
    const result = error as {stdout?: string; stderr?: string}
    return `${result.stdout ?? ''}${result.stderr ?? ''}`
  }
}

function writeFixtureIn(scopeDir: string, source: string, extension = 'tsx'): string {
  const dir = join(workDir, scopeDir)
  mkdirSync(dir, {recursive: true})
  const path = join(dir, `fixture-${counter}.${extension}`)
  counter += 1
  writeFileSync(path, source)
  return path
}

function lintIn(scopeDir: string, source: string, extension = 'tsx'): string {
  return runOxlint([writeFixtureIn(scopeDir, source, extension)])
}

const failures: string[] = []

function check(name: string, run: () => void): void {
  try {
    run()
    console.log(`PASS ${name}`)
  } catch (error) {
    failures.push(name)
    console.log(`FAIL ${name}: ${(error as Error).message}`)
  }
}

function expect(condition: boolean, detail: string): void {
  if (!condition) throw new Error(detail)
}

check('window.location assignment fires', () => {
  const output = lintIn(IN_SCOPE_SITE, "export const go = () => {\n  window.location = '/next'\n}\n")
  expect(output.includes('router-native-urls'), 'expected a report')
  expect(output.includes(LOCATION_WRITE_MESSAGE), 'expected the location write message')
})

check('window.location.href assignment fires', () => {
  const output = lintIn(IN_SCOPE_SITE, "export const go = () => {\n  window.location.href = '/next'\n}\n")
  expect(output.includes('router-native-urls'), 'expected a report')
  expect(output.includes(LOCATION_WRITE_MESSAGE), 'expected the location write message')
})

check('window.location.hash assignment fires', () => {
  const output = lintIn(IN_SCOPE_SITE, "export const go = () => {\n  window.location.hash = '#draft'\n}\n")
  expect(output.includes('router-native-urls'), 'expected a report')
  expect(output.includes(LOCATION_WRITE_MESSAGE), 'expected the location write message')
})

check('window.location.assign call fires', () => {
  const output = lintIn(IN_SCOPE_SITE, "export const go = () => {\n  window.location.assign('/next')\n}\n")
  expect(output.includes('router-native-urls'), 'expected a report')
  expect(output.includes(LOCATION_WRITE_MESSAGE), 'expected the location write message')
})

check('window.location.replace call fires', () => {
  const output = lintIn(IN_SCOPE_SITE, "export const go = () => {\n  window.location.replace('/next')\n}\n")
  expect(output.includes('router-native-urls'), 'expected a report')
  expect(output.includes(LOCATION_WRITE_MESSAGE), 'expected the location write message')
})

check('history.pushState call fires', () => {
  const output = lintIn(IN_SCOPE_SITE, "export const go = () => {\n  history.pushState({}, '', '/next')\n}\n")
  expect(output.includes('router-native-urls'), 'expected a report')
  expect(output.includes(HISTORY_MUTATION_MESSAGE), 'expected the history mutation message')
})

check('history.replaceState call fires', () => {
  const output = lintIn(IN_SCOPE_SITE, "export const go = () => {\n  history.replaceState({}, '', '/next')\n}\n")
  expect(output.includes('router-native-urls'), 'expected a report')
  expect(output.includes(HISTORY_MUTATION_MESSAGE), 'expected the history mutation message')
})

check('window.history access fires', () => {
  const output = lintIn(IN_SCOPE_SITE, 'export const depth = () => window.history.length\n')
  expect(output.includes('router-native-urls'), 'expected a report')
  expect(output.includes(HISTORY_ACCESS_MESSAGE), 'expected the history access message')
})

check('window.history.pushState fires as history access', () => {
  const output = lintIn(IN_SCOPE_SITE, "export const go = () => {\n  window.history.pushState({}, '', '/next')\n}\n")
  expect(output.includes('router-native-urls'), 'expected a report')
  expect(output.includes(HISTORY_ACCESS_MESSAGE), 'expected the history access message')
})

check('window.history.back call fires', () => {
  const output = lintIn(IN_SCOPE_SITE, 'export const back = () => {\n  window.history.back()\n}\n')
  expect(output.includes('router-native-urls'), 'expected a report')
  expect(output.includes(HISTORY_ACCESS_MESSAGE), 'expected the history access message')
})

check('reading window.location.href does not fire', () => {
  const output = lintIn(IN_SCOPE_SITE, 'export const current = () => window.location.href\n')
  expect(!output.includes('router-native-urls'), 'reading window.location must not fire')
})

check('window.location.reload does not fire', () => {
  const output = lintIn(IN_SCOPE_SITE, 'export const refresh = () => {\n  window.location.reload()\n}\n')
  expect(!output.includes('router-native-urls'), 'window.location.reload must not fire')
})

check('bare history.back does not fire', () => {
  const output = lintIn(IN_SCOPE_SITE, 'export const back = () => {\n  history.back()\n}\n')
  expect(!output.includes('router-native-urls'), 'bare history.back must not fire')
})

check('assignment to a non window location does not fire', () => {
  const output = lintIn(
    IN_SCOPE_SITE,
    "export const set = (location: {href: string}) => {\n  location.href = '/next'\n}\n",
  )
  expect(!output.includes('router-native-urls'), 'a local location object must not fire')
})

check('router navigate call does not fire', () => {
  const output = lintIn(
    IN_SCOPE_SITE,
    'export const go = (navigate: (opts: unknown) => void) => {\n  navigate({replace: true, resetScroll: false, hashScrollIntoView: false})\n}\n',
  )
  expect(!output.includes('router-native-urls'), 'the router navigate API must not fire')
})

check('violation in a packages file fires', () => {
  const output = lintIn(IN_SCOPE_PACKAGE, "export const go = () => {\n  window.location.href = '/next'\n}\n")
  expect(output.includes('router-native-urls'), 'a packages violation must fire')
  expect(output.includes(LOCATION_WRITE_MESSAGE), 'expected the location write message')
})

check('violation outside apps/site and packages does not fire', () => {
  const output = lintIn(OUT_OF_SCOPE, "export const go = () => {\n  window.location.href = '/next'\n}\n")
  expect(!output.includes('router-native-urls'), 'an out of scope file must not fire')
})

check('two file run reports only the in scope violation', () => {
  const firing = writeFixtureIn(IN_SCOPE_SITE, "export const go = () => {\n  window.location.href = '/next'\n}\n")
  const clean = writeFixtureIn(OUT_OF_SCOPE, "export const go = () => {\n  window.location.href = '/next'\n}\n")
  const reportLines = runOxlint([firing, clean])
    .split('\n')
    .filter((line) => line.includes('router-native-urls'))
  expect(reportLines.length > 0, 'expected the in scope fixture to report')
  expect(
    reportLines.every((line) => line.includes(firing)),
    'reports must only reference the in scope fixture',
  )
  expect(
    reportLines.every((line) => !line.includes(clean)),
    'the out of scope fixture must not report',
  )
})

check('zero allowlist: two distinct in scope files both fire', () => {
  const first = writeFixtureIn(IN_SCOPE_SITE, "export const a = () => {\n  window.location.href = '/a'\n}\n")
  const second = writeFixtureIn(IN_SCOPE_PACKAGE, "export const b = () => {\n  window.location.href = '/b'\n}\n")
  const output = runOxlint([first, second])
  expect(output.includes(first), 'the first in scope file must report')
  expect(output.includes(second), 'the second in scope file must report')
})

check('scope helper accepts an apps/site path', () => {
  expect(isRouterNativeUrlsInScope(join(repoRoot, 'apps/site/src/routes/x.tsx')), 'apps/site must be in scope')
})

check('scope helper accepts a packages path', () => {
  expect(isRouterNativeUrlsInScope(join(repoRoot, 'packages/napl-editor/src/x.tsx')), 'packages must be in scope')
})

check('scope helper rejects a tools path', () => {
  expect(!isRouterNativeUrlsInScope(join(repoRoot, 'tools/oxlint/x.ts')), 'tools must be out of scope')
})

check('scope helper rejects a repo src path', () => {
  expect(!isRouterNativeUrlsInScope(join(repoRoot, 'src/x.ts')), 'repo src must be out of scope')
})

check('computed string key window.location write fires', () => {
  const output = lintIn(IN_SCOPE_SITE, "export const go = () => {\n  window['location'].href = '/next'\n}\n")
  expect(output.includes('router-native-urls'), 'expected a report')
  expect(output.includes(LOCATION_WRITE_MESSAGE), 'expected the location write message')
})

check('computed string key history.replaceState fires', () => {
  const output = lintIn(IN_SCOPE_SITE, "export const go = () => {\n  history['replaceState']({}, '', '/next')\n}\n")
  expect(output.includes('router-native-urls'), 'expected a report')
  expect(output.includes(HISTORY_MUTATION_MESSAGE), 'expected the history mutation message')
})

check('computed string key window.history access fires', () => {
  const output = lintIn(IN_SCOPE_SITE, "export const depth = () => window['history'].length\n")
  expect(output.includes('router-native-urls'), 'expected a report')
  expect(output.includes(HISTORY_ACCESS_MESSAGE), 'expected the history access message')
})

check('template string key window.history access fires', () => {
  const output = lintIn(IN_SCOPE_SITE, 'export const depth = () => window[`history`].length\n')
  expect(output.includes('router-native-urls'), 'expected a report')
  expect(output.includes(HISTORY_ACCESS_MESSAGE), 'expected the history access message')
})

check('variable key access does not fire', () => {
  const output = lintIn(IN_SCOPE_SITE, "export const read = (key: 'location' | 'history') => window[key]\n")
  expect(!output.includes('router-native-urls'), 'a dynamic variable key must not fire')
})

try {
  if (failures.length > 0) {
    console.error(`${failures.length} router-native-urls test(s) failed`)
    process.exitCode = 1
  } else {
    console.log('all router-native-urls tests passed')
  }
} finally {
  rmSync(workDir, {recursive: true, force: true})
}
