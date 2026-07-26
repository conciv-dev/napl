import {execFileSync} from 'node:child_process'
import {mkdtempSync, rmSync, writeFileSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {join} from 'node:path'
import process from 'node:process'
import {APPROVED_REACT_HOOKS_ALLOWLIST, isApprovedReactHooksAllowlisted, toRepoRelativePath} from './napl-rules.js'

const MESSAGE =
  'useState/useEffect/useRef require maintainer approval: ask, then record approval by adding this file to the allowlist in tools/oxlint'

const repoRoot = process.cwd()
const oxlintBin = join(repoRoot, 'node_modules', '.bin', 'oxlint')
const pluginPath = join(repoRoot, 'tools', 'oxlint', 'napl-rules.js')
const workDir = mkdtempSync(join(tmpdir(), 'approved-react-hooks-'))
const configPath = join(workDir, 'config.json')

writeFileSync(
  configPath,
  JSON.stringify({
    jsPlugins: [{name: 'napl', specifier: pluginPath}],
    categories: {correctness: 'off'},
    rules: {'napl/approved-react-hooks': 'error'},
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

function writeFixture(source: string, extension: string): string {
  const path = join(workDir, `fixture-${counter}.${extension}`)
  counter += 1
  writeFileSync(path, source)
  return path
}

function lint(source: string, extension = 'tsx'): string {
  return runOxlint([writeFixture(source, extension)])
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

check('named value import from react fires', () => {
  const output = lint("import {useState} from 'react'\nexport const A = () => useState(0)\n")
  expect(output.includes('approved-react-hooks'), 'expected a report')
  expect(output.includes(MESSAGE), 'expected the approval message')
})

check('aliased import from react fires', () => {
  const output = lint("import {useState as useS} from 'react'\nexport const A = () => useS(0)\n")
  expect(output.includes('approved-react-hooks'), 'expected a report')
})

check('namespace react member access fires', () => {
  const output = lint("import * as React from 'react'\nexport const A = () => React.useState(0)\n")
  expect(output.includes('approved-react-hooks'), 'expected a report')
})

check('default react import member access fires', () => {
  const output = lint("import React from 'react'\nexport const A = () => React.useState(0)\n")
  expect(output.includes('approved-react-hooks'), 'expected a report')
})

check('require destructure from react fires', () => {
  const output = lint("const {useEffect} = require('react')\nexport const A = () => useEffect(() => undefined, [])\n")
  expect(output.includes('approved-react-hooks'), 'expected a report')
})

check('type only import does not fire', () => {
  const output = lint(
    "import type {useState} from 'react'\nimport {type useRef} from 'react'\nexport type X = typeof useState | typeof useRef\n",
  )
  expect(!output.includes('approved-react-hooks'), 'expected no report')
})

check('object property named like a hook does not fire', () => {
  const output = lint(
    'const o = {useRef: 1, useState: 2}\nconst useEffect = () => 3\nexport const y = o.useRef + o.useState + useEffect()\n',
  )
  expect(!output.includes('approved-react-hooks'), 'expected no report')
})

check('import from preact does not fire', () => {
  const output = lint("import {useState} from 'preact/hooks'\nexport const A = () => useState(0)\n")
  expect(!output.includes('approved-react-hooks'), 'expected no report')
})

check('two file run resets per file state', () => {
  const firing = writeFixture("import {useState} from 'react'\nexport const A = () => useState(0)\n", 'tsx')
  const clean = writeFixture("import {useState} from 'preact/hooks'\nexport const B = () => useState(0)\n", 'tsx')
  const reportLines = runOxlint([firing, clean])
    .split('\n')
    .filter((line) => line.includes('approved-react-hooks'))
  expect(reportLines.length > 0, 'expected the firing fixture to report')
  expect(
    reportLines.every((line) => line.includes(firing)),
    'reports must only reference the firing fixture',
  )
  expect(
    reportLines.every((line) => !line.includes(clean)),
    'the clean fixture must not report',
  )
})

const sampleEntry = 'apps/site/src/components/tutorial/tutorial-nav-sheet.tsx'

check('allowlist contains the sample entry', () => {
  expect(APPROVED_REACT_HOOKS_ALLOWLIST.has(sampleEntry), 'sample entry missing from allowlist')
})

check('absolute allowlisted path is skipped', () => {
  expect(isApprovedReactHooksAllowlisted(join(repoRoot, sampleEntry)), 'absolute allowlisted path should skip')
})

check('relative allowlisted path is skipped', () => {
  expect(isApprovedReactHooksAllowlisted(sampleEntry), 'relative allowlisted path should skip')
})

check('repo relative resolution strips the root prefix', () => {
  expect(
    toRepoRelativePath(join(repoRoot, sampleEntry)) === sampleEntry,
    'toRepoRelativePath should return the repo relative path',
  )
})

check('suffix collision path is not skipped', () => {
  expect(
    !isApprovedReactHooksAllowlisted(join(repoRoot, 'vendor', sampleEntry)),
    'a nested vendor path must not inherit approval',
  )
})

check('unlisted sibling path is not skipped', () => {
  expect(
    !isApprovedReactHooksAllowlisted(join(repoRoot, 'apps/site/src/lib/not-listed.ts')),
    'an unlisted file must not be skipped',
  )
})

check('allowlisted file does not fire when oxlint runs from a nested cwd', () => {
  const allowlistedFile = join(repoRoot, sampleEntry)
  const nestedCwd = join(repoRoot, 'apps', 'site')
  const output = runOxlint([allowlistedFile], nestedCwd)
  expect(!output.includes('approved-react-hooks'), 'allowlisted file must not fire from a nested cwd')
})

try {
  if (failures.length > 0) {
    console.error(`${failures.length} approved-react-hooks test(s) failed`)
    process.exitCode = 1
  } else {
    console.log('all approved-react-hooks tests passed')
  }
} finally {
  rmSync(workDir, {recursive: true, force: true})
}
