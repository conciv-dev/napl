import {readFileSync} from 'node:fs'
import {join} from 'node:path'
import process from 'node:process'

const repoRoot = process.cwd()

const AUTHORED_CSS = ['apps/site/src/styles/app.css', 'packages/napl-editor/src/styles.css']

const CLASS_TOKEN = /\.[-_a-zA-Z][\w-]*/g

export interface CssSelectorViolation {
  line: number
  selector: string
  token: string
}

const lineOf = (source: string, index: number): number => {
  let line = 1
  for (let i = 0; i < index && i < source.length; i += 1) {
    if (source[i] === '\n') line += 1
  }
  return line
}

export const findNonCmClassSelectors = (source: string): CssSelectorViolation[] => {
  const violations: CssSelectorViolation[] = []
  let buffer = ''
  let bufferStart = 0
  let inString: string | null = null
  let inComment = false
  let i = 0

  const processPrelude = (): void => {
    const trimmed = buffer.trim()
    buffer = ''
    if (trimmed === '' || trimmed.startsWith('@')) return
    CLASS_TOKEN.lastIndex = 0
    let match: RegExpExecArray | null
    while ((match = CLASS_TOKEN.exec(trimmed)) !== null) {
      const token = match[0].slice(1)
      if (!token.startsWith('cm-')) violations.push({line: lineOf(source, bufferStart), selector: trimmed, token})
    }
  }

  while (i < source.length) {
    const ch = source[i]
    const next = source[i + 1]
    if (inComment) {
      if (ch === '*' && next === '/') {
        inComment = false
        i += 2
        continue
      }
      i += 1
      continue
    }
    if (inString) {
      if (ch === '\\') {
        i += 2
        continue
      }
      if (ch === inString) inString = null
      i += 1
      continue
    }
    if (ch === '/' && next === '*') {
      inComment = true
      i += 2
      continue
    }
    if (ch === '"' || ch === "'") {
      inString = ch
      i += 1
      continue
    }
    if (ch === '{') {
      processPrelude()
      i += 1
      continue
    }
    if (ch === '}' || ch === ';') {
      buffer = ''
      i += 1
      continue
    }
    if (ch !== ' ' && ch !== '\n' && ch !== '\t' && ch !== '\r') {
      if (buffer.trim() === '') bufferStart = i
    }
    buffer += ch
    i += 1
  }

  return violations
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

check('detects a non-cm class selector', () => {
  const out = findNonCmClassSelectors('.napl-playground__chrome {\n  display: flex;\n}\n')
  expect(out.length === 1 && out[0]?.token === 'napl-playground__chrome', 'expected the offending token')
})

check('allows cm-* selectors', () => {
  expect(findNonCmClassSelectors('.cm-napl-host .cm-scroller { overflow: auto; }\n').length === 0, 'cm-* must pass')
})

check('allows element, :root, attribute and at-rule preludes', () => {
  const source =
    'html { color: red; }\n' +
    ':root { --x: 1px; }\n' +
    '[data-napl-surface] { --napl-bg: #000; }\n' +
    'html > body[data-scroll-locked] { margin-right: 0; }\n' +
    '@media (prefers-reduced-motion: reduce) { .cm-napl-card { animation: none; } }\n'
  expect(findNonCmClassSelectors(source).length === 0, 'base and token layers must pass')
})

check('ignores dots inside values, strings and keyframes', () => {
  const source =
    ".cm-napl-card__jump { transform: scale(0.97); font-family: var(--napl-mono, 'SF Mono', Menlo); }\n" +
    '@keyframes naplTooltipIn { from { transform: scale(0.97) translateY(2px); } to { opacity: 1; } }\n'
  expect(findNonCmClassSelectors(source).length === 0, 'values, strings and keyframes must not register')
})

check('ignores commented-out selectors', () => {
  expect(
    findNonCmClassSelectors('/* .napl-playground { display: none } */\n.cm-napl-host { height: 100%; }\n').length === 0,
    'commented selectors must be skipped',
  )
})

check('every authored CSS file targets only .cm-* class selectors', () => {
  for (const relative of AUTHORED_CSS) {
    const source = readFileSync(join(repoRoot, relative), 'utf8')
    const violations = findNonCmClassSelectors(source)
    const rendered = violations.map((v) => `  ${relative}:${v.line} .${v.token} in "${v.selector}"`).join('\n')
    expect(violations.length === 0, `authored CSS must only target .cm-* selectors:\n${rendered}`)
  }
})

if (failures.length > 0) {
  console.error(`${failures.length} authored-css-selectors test(s) failed`)
  process.exitCode = 1
} else {
  console.log('all authored-css-selectors tests passed')
}
