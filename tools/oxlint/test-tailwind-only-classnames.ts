import {execFileSync} from 'node:child_process'
import {mkdtempSync, rmSync, writeFileSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import process from 'node:process'
import {isCustomClassToken, isTailwindOnlyInScope} from './napl-rules.js'

const MESSAGE = 'className may only use Tailwind utilities or .cm-* classes'

const repoRoot = process.cwd()
const oxlintBin = join(repoRoot, 'node_modules', '.bin', 'oxlint')
const pluginPath = join(repoRoot, 'tools', 'oxlint', 'napl-rules.js')
const workDir = mkdtempSync(join(tmpdir(), 'tailwind-only-classnames-'))
const configPath = join(workDir, 'config.json')

writeFileSync(
  configPath,
  JSON.stringify({
    jsPlugins: [{name: 'napl', specifier: pluginPath}],
    categories: {correctness: 'off'},
    rules: {'napl/tailwind-only-classnames': 'error'},
  }),
)

let counter = 0

function runOxlint(paths: readonly string[], cwd = repoRoot): string {
  try {
    return execFileSync(oxlintBin, ['--config', configPath, ...paths], {cwd, encoding: 'utf8'})
  } catch (error) {
    const result = error as {stdout?: string; stderr?: string}
    return `${result.stdout ?? ''}${result.stderr ?? ''}`
  }
}

function writeFixture(source: string): string {
  const path = join(repoRoot, 'apps', 'site', 'src', `tailwind-fixture-${counter}.tsx`)
  counter += 1
  writeFileSync(path, source)
  return path
}

function lint(source: string): {output: string; path: string} {
  const path = writeFixture(source)
  try {
    return {output: runOxlint([path]), path}
  } finally {
    rmSync(path, {force: true})
  }
}

function lintNamed(basename: string, source: string): {output: string; path: string} {
  const path = join(repoRoot, 'apps', 'site', 'src', basename)
  writeFileSync(path, source)
  try {
    return {output: runOxlint([path]), path}
  } finally {
    rmSync(path, {force: true})
  }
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

check('bare napl BEM class in a string literal fires', () => {
  const {output} = lint('export const A = () => <div className="napl-playground__tab" />\n')
  expect(output.includes('tailwind-only-classnames'), 'expected a report')
  expect(output.includes(MESSAGE), 'expected the message')
})

check('bare napl class in a template literal fires', () => {
  const {output} = lint('export const A = ({x}: {x: string}) => <div className={`napl-playground ${x}`} />\n')
  expect(output.includes('tailwind-only-classnames'), 'expected a report')
})

check('napl class inside a clsx call fires', () => {
  const {output} = lint(
    'declare const clsx: (...a: unknown[]) => string\n' +
      'export const A = ({on}: {on: boolean}) => <div className={clsx("flex", on && "napl-example--static")} />\n',
  )
  expect(output.includes('tailwind-only-classnames'), 'expected a report')
})

check('napl class as a clsx object key fires', () => {
  const {output} = lint(
    'declare const clsx: (...a: unknown[]) => string\n' +
      'export const A = ({on}: {on: boolean}) => <div className={clsx({"napl-editor": on})} />\n',
  )
  expect(output.includes('tailwind-only-classnames'), 'expected a report')
})

check('tailwind utilities and cm classes do not fire', () => {
  const {output} = lint(
    'export const A = () => <div className="flex flex-col gap-2.5 dark uppercase cm-napl-host block my-5" />\n',
  )
  expect(!output.includes('tailwind-only-classnames'), 'expected no report')
})

check('arbitrary values and variants referencing napl do not fire', () => {
  const {output} = lint(
    'export const A = () => <div className="bg-[var(--napl-bg)] border-[var(--napl-border)] ' +
      'hover:bg-[color-mix(in_srgb,var(--napl-text)_5%,transparent)] aria-selected:border-b-[var(--napl-accent)] ' +
      '[&_[data-napl-surface]_.cm-editor]:max-h-[440px]! [&_[data-testid=napl-playground-output]]:hidden" />\n',
  )
  expect(!output.includes('tailwind-only-classnames'), 'expected no report')
})

check('bare non-tailwind tokens are flagged under default-deny', () => {
  for (const token of ['foo', 'legacy-card', 'button--active']) {
    const {output} = lint(`export const A = () => <div className="flex ${token}" />\n`)
    expect(output.includes('tailwind-only-classnames'), `expected ${token} to be reported`)
    expect(output.includes(token), `expected ${token} in the message`)
  }
})

check('a same-file resolvable const with a custom value fires', () => {
  const {output} = lint("const BAD = 'napl-legacy'\nexport const A = () => <div className={BAD} />\n")
  expect(output.includes('tailwind-only-classnames'), 'expected a report for the resolved const')
})

check('a same-file resolvable const member with a custom value fires', () => {
  const {output} = lint("const S = {tab: 'legacy-card'}\nexport const A = () => <div className={S.tab} />\n")
  expect(output.includes('tailwind-only-classnames'), 'expected a report for the resolved member')
})

check('a same-file resolvable tailwind const does not fire', () => {
  const {output} = lint("const OK = 'flex flex-col'\nexport const A = () => <div className={`${OK} dark`} />\n")
  expect(!output.includes('tailwind-only-classnames'), 'expected no report')
})

check('a cross-module imported identifier stays out of reach', () => {
  const {output} = lint(
    "import {PLAYGROUND} from '@napl-lang/editor'\nexport const A = () => <div className={PLAYGROUND} />\n",
  )
  expect(!output.includes('tailwind-only-classnames'), 'imported identifiers cannot be resolved same-file')
})

check('napl in a non-className attribute does not fire', () => {
  const {output} = lint('export const A = () => <div data-testid="napl-playground-output" className="flex" />\n')
  expect(!output.includes('tailwind-only-classnames'), 'expected no report')
})

check('isCustomClassToken classifies representative tokens', () => {
  for (const bad of [
    'napl-playground',
    'napl-playground__tab',
    'napl-example--static',
    'foo__bar',
    'foo',
    'legacy-card',
    'button--active',
  ]) {
    expect(isCustomClassToken(bad), `expected ${bad} to be a custom token`)
  }
  for (const good of [
    'flex',
    'dark',
    'block',
    'my-5',
    'cm-napl-host',
    'hover:text-[var(--napl-text)]',
    'bg-[var(--napl-bg)]',
    '[&_[data-napl-surface]]:hidden',
    'motion-reduce:transition-none',
    'group/button',
    '**:data-[slot=x]:ml-auto',
    'fd-prose',
    '[font:inherit]',
    '-mt-4',
    'max-h-[min(72vh,620px)]',
  ]) {
    expect(!isCustomClassToken(good), `expected ${good} to be allowed`)
  }
})

check('an exported const with a custom token in a *-classes.ts module fires', () => {
  const {output} = lintNamed('fixture-classes.ts', "export const BAD = 'flex napl-legacy'\n")
  expect(output.includes('tailwind-only-classnames'), 'expected a report')
  expect(output.includes('napl-legacy'), 'expected the custom token in the message')
})

check('a template-literal exported const with a custom token in a *-classes.ts module fires', () => {
  const {output} = lintNamed('fixture-classes.ts', 'export const BAD = `flex napl-playground__tab`\n')
  expect(output.includes('tailwind-only-classnames'), 'expected a report for the template literal')
})

check('pure Tailwind and cm-* exported consts in a *-classes.ts module pass', () => {
  const {output} = lintNamed(
    'fixture-classes.ts',
    "export const OK = 'flex flex-col gap-2.5 cm-napl-host bg-[var(--napl-bg)] [font:inherit]'\n" +
      'export const ALSO = `hover:text-[var(--napl-text)] aria-selected:border-b-[var(--napl-accent)]`\n',
  )
  expect(!output.includes('tailwind-only-classnames'), `expected no report, got:\n${output}`)
})

check('an arbitrary string const in a non-*-classes filename does not fire', () => {
  const {output} = lintNamed('fixture-plain.ts', "export const MESSAGE = 'napl-legacy button--active'\n")
  expect(!output.includes('tailwind-only-classnames'), 'ordinary string constants must not be validated')
})

check('scope helper includes apps/site and packages, excludes tools', () => {
  expect(isTailwindOnlyInScope(join(repoRoot, 'apps/site/src/x.tsx')), 'apps/site should be in scope')
  expect(isTailwindOnlyInScope(join(repoRoot, 'packages/napl-editor/src/x.tsx')), 'packages should be in scope')
  expect(!isTailwindOnlyInScope(join(repoRoot, 'tools/oxlint/x.ts')), 'tools should be out of scope')
})

check('the converted tree does not fire', () => {
  const output = runOxlint([join(repoRoot, 'apps/site/src'), join(repoRoot, 'packages/napl-editor/src')])
  expect(!output.includes('tailwind-only-classnames'), `expected a clean tree, got:\n${output}`)
})

try {
  if (failures.length > 0) {
    console.error(`${failures.length} tailwind-only-classnames test(s) failed`)
    process.exitCode = 1
  } else {
    console.log('all tailwind-only-classnames tests passed')
  }
} finally {
  rmSync(workDir, {recursive: true, force: true})
}
