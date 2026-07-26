import {readdirSync, readFileSync} from 'node:fs'
import {join} from 'node:path'
import process from 'node:process'
import {fileURLToPath} from 'node:url'
import {computeLineStarts, createScanner, formatSyntaxKind, LanguageVariant} from 'typescript/unstable/ast'

const repoRoot = process.cwd()
const e2eDir = join(repoRoot, 'apps', 'site', 'test', 'e2e')

export type Violation = {file: string; line: number; rule: string; text: string}

type SanctionedException = {file: string; line: number; rule: string; reason: string}

export const RULE_BOUNDING_BOX = 'boundingBox / getBoundingClientRect is banned'
export const RULE_EXPECT_POLL = 'expect.poll is banned'
export const RULE_WAIT_FOR_TIMEOUT = 'waitForTimeout is banned'
export const RULE_BANNED_SELECTOR = 'data-testid or a class or id locator is banned'
export const RULE_EXPECT_IMPORT = "expect imported from a source other than 'playwright/test'"

export const SANCTIONED_EXCEPTIONS: SanctionedException[] = [
  {
    file: 'apps/site/test/e2e/hero-hydration.it.test.ts',
    line: 28,
    rule: RULE_BOUNDING_BOX,
    reason:
      'Layout-shift comparison. The test named claim is "no layout shift"; it measures the SSR fallback box against the hydrated live box.',
  },
  {
    file: 'apps/site/test/e2e/hero-hydration.it.test.ts',
    line: 36,
    rule: RULE_BOUNDING_BOX,
    reason:
      'Layout-shift comparison. Live editor box measured against the fallback box for the "no layout shift" claim.',
  },
  {
    file: 'apps/site/test/e2e/docs-surface.it.test.ts',
    line: 88,
    rule: RULE_BOUNDING_BOX,
    reason:
      'Editor-size layout claim. Test named claim is "keeps a docs NaplExample editor bounded within the viewport"; the editor caps its height and scrolls internally rather than growing the page.',
  },
  {
    file: 'apps/site/test/e2e/playground.it.test.ts',
    line: 119,
    rule: RULE_BOUNDING_BOX,
    reason:
      'Editor-size layout claim. Test named claim is "keeps the interactive editor bounded within the viewport"; the editor caps its height and scrolls internally rather than growing the page.',
  },
  {
    file: 'apps/site/test/e2e/playground.it.test.ts',
    line: 144,
    rule: RULE_BOUNDING_BOX,
    reason:
      'Pane-width layout claim. Test named claim is "single full-width language region"; the prompt region width is measured against the example width.',
  },
  {
    file: 'apps/site/test/e2e/playground.it.test.ts',
    line: 145,
    rule: RULE_BOUNDING_BOX,
    reason: 'Pane-width layout claim. Example width baseline for the "single full-width language region" claim.',
  },
  {
    file: 'apps/site/test/e2e/playground.it.test.ts',
    line: 161,
    rule: RULE_BOUNDING_BOX,
    reason:
      'Pane-resize layout claim. Test named claim is "drags the divider and widens the prompt pane"; baseline prompt width before the drag.',
  },
  {
    file: 'apps/site/test/e2e/playground.it.test.ts',
    line: 164,
    rule: RULE_BOUNDING_BOX,
    reason: 'Pane-resize layout claim. Divider geometry drives the pointer drag that resizes the prompt pane.',
  },
  {
    file: 'apps/site/test/e2e/playground.it.test.ts',
    line: 173,
    rule: RULE_BOUNDING_BOX,
    reason: 'Pane-resize layout claim. Asserts the prompt pane width grew after the divider drag.',
  },
  {
    file: 'apps/site/test/e2e/source.it.test.ts',
    line: 71,
    rule: RULE_BOUNDING_BOX,
    reason:
      'Pane-resize layout claim. Test named claim is "resizes panels by dragging the divider"; baseline divider geometry anchors and drives the drag.',
  },
  {
    file: 'apps/site/test/e2e/source.it.test.ts',
    line: 80,
    rule: RULE_BOUNDING_BOX,
    reason: 'Pane-resize layout claim. Asserts the divider moved right after the drag.',
  },
  {
    file: 'apps/site/test/e2e/source.it.test.ts',
    line: 169,
    rule: RULE_BOUNDING_BOX,
    reason:
      'Tooltip-position layout claim. Test named claim is "renders the attribution tooltip below the pane header, never overlapping it"; card top measured against the header.',
  },
  {
    file: 'apps/site/test/e2e/source.it.test.ts',
    line: 170,
    rule: RULE_BOUNDING_BOX,
    reason: 'Tooltip-position layout claim. Editor/header box is the reference for the tooltip-overlap comparison.',
  },
  {
    file: 'apps/site/test/e2e/docs-surface.it.test.ts',
    line: 36,
    rule: RULE_EXPECT_POLL,
    reason:
      'Syntax-highlight assertion. Test named claim is "highlights fenced code blocks in the docs"; it aggregates computed token colors across an unknown set of docs code spans. No user-facing locator or web-first assertion expresses "fenced code is highlighted".',
  },
  {
    file: 'apps/site/test/e2e/docs-surface.it.test.ts',
    line: 86,
    rule: RULE_EXPECT_POLL,
    reason:
      'Syntax-highlight assertion aggregates computed token colors across an unknown set of spans. No user-facing locator or web-first assertion expresses "tokens are colored"; not a locator/URL/storage read.',
  },
  {
    file: 'apps/site/test/e2e/source.it.test.ts',
    line: 79,
    rule: RULE_EXPECT_POLL,
    reason:
      'Pane-resize layout claim. Test named claim is "resizes panels by dragging the divider"; it polls the divider x position until it moves right after the drag. No web-first assertion expresses a numeric position increase.',
  },
  {
    file: 'apps/site/test/e2e/source.it.test.ts',
    line: 197,
    rule: RULE_EXPECT_POLL,
    reason:
      'Syntax-highlight assertion aggregates computed token colors across an unknown set of spans. No user-facing locator or web-first assertion expresses "tokens are colored"; not a locator/URL/storage read.',
  },
  {
    file: 'apps/site/test/e2e/playground.it.test.ts',
    line: 172,
    rule: RULE_EXPECT_POLL,
    reason:
      'Pane-resize layout claim. Test named claim is "drags the divider and widens the prompt pane"; it polls the prompt-pane width until it grows after the drag. No web-first assertion expresses a numeric width increase.',
  },
  {
    file: 'apps/site/test/e2e/theme-cookie-persistence.it.test.ts',
    line: 30,
    rule: RULE_EXPECT_POLL,
    reason:
      'Storage assertion on the http-only napl-prefs cookie. Test named claim is "theme persists through the http-only napl-prefs cookie"; it re-fetches the SSR HTML gated on the cookie to prove persistence. The cookie is unreadable from the DOM, so no web-first form exists.',
  },
  {
    file: 'apps/site/test/e2e/theme-ssr-explicit-choice.it.test.ts',
    line: 34,
    rule: RULE_EXPECT_POLL,
    reason:
      'Storage assertion on the http-only napl-prefs cookie. Test named claim is "explicit theme is served from ssr without the pre-paint resolver"; it re-fetches server HTML gated on the cookie to confirm the chosen theme class. The cookie is unreadable from the DOM, so no web-first form exists.',
  },
  {
    file: 'apps/site/test/e2e/theme-toggle-no-web-storage.it.test.ts',
    line: 28,
    rule: RULE_EXPECT_POLL,
    reason:
      'Storage assertion on the http-only napl-prefs cookie. Test named claim is "theme toggle keeps web storage empty and routes prefs to the cookie"; it polls for the presence of the napl-prefs cookie. An http-only cookie is unreadable from the DOM, so no web-first form exists.',
  },
  {
    file: 'apps/site/test/e2e/theme-toggle-no-web-storage.it.test.ts',
    line: 33,
    rule: RULE_EXPECT_POLL,
    reason:
      'Storage assertion on the http-only napl-prefs cookie. An http-only cookie is unreadable from the DOM, so no web-first form exists; the contract permits expect.poll for storage reads.',
  },
]

function isSanctioned(relativeFile: string, line: number, rule: string): boolean {
  return SANCTIONED_EXCEPTIONS.some(
    (entry) => entry.file === relativeFile && entry.line === line && entry.rule === rule,
  )
}

type Token = {kind: string; text: string; value: string; start: number; line: number}

const DIVISION_PREV = new Set<string>([
  'Identifier',
  'PrivateIdentifier',
  'NumericLiteral',
  'BigIntLiteral',
  'StringLiteral',
  'RegularExpressionLiteral',
  'NoSubstitutionTemplateLiteral',
  'TemplateTail',
  'CloseParenToken',
  'CloseBracketToken',
  'ThisKeyword',
  'SuperKeyword',
  'TrueKeyword',
  'FalseKeyword',
  'NullKeyword',
  'PlusPlusToken',
  'MinusMinusToken',
])

function regexAllowedAfter(prevKind: string): boolean {
  return !DIVISION_PREV.has(prevKind)
}

function newScanner() {
  return createScanner(true, LanguageVariant.Standard)
}

function endOfFileKind(): number {
  const scanner = newScanner()
  scanner.setText('')
  return scanner.scan()
}

const EOF_KIND = endOfFileKind()

function lineAtOffset(lineStarts: readonly number[], offset: number): number {
  let low = 0
  let high = lineStarts.length - 1
  while (low < high) {
    const mid = (low + high + 1) >> 1
    if (lineStarts[mid] <= offset) low = mid
    else high = mid - 1
  }
  return low + 1
}

function lineTextOf(source: string, lineStarts: readonly number[], line: number): string {
  const start = lineStarts[line - 1]
  const end = line < lineStarts.length ? lineStarts[line] - 1 : source.length
  return source.slice(start, end)
}

function tokenize(source: string, lineStarts: readonly number[]): Token[] {
  const scanner = newScanner()
  scanner.setText(source)
  const tokens: Token[] = []
  const braceStack: string[] = []
  const limit = source.length + 16
  let guard = 0
  let prevKind = ''
  let kind = scanner.scan()
  while (kind !== EOF_KIND && guard < limit) {
    guard++
    let name = formatSyntaxKind(kind)
    if ((name === 'SlashToken' || name === 'SlashEqualsToken') && regexAllowedAfter(prevKind)) {
      kind = scanner.reScanSlashToken()
      name = formatSyntaxKind(kind)
    }
    if (name === 'OpenBraceToken') {
      braceStack.push('brace')
    } else if (name === 'TemplateHead') {
      braceStack.push('template')
    } else if (name === 'CloseBraceToken' && braceStack.pop() === 'template') {
      kind = scanner.reScanTemplateToken(false)
      name = formatSyntaxKind(kind)
      if (name === 'TemplateMiddle') braceStack.push('template')
    }
    const start = scanner.getTokenStart()
    tokens.push({
      kind: name,
      text: scanner.getTokenText(),
      value: name === 'StringLiteral' || name === 'NoSubstitutionTemplateLiteral' ? scanner.getTokenValue() : '',
      start,
      line: lineAtOffset(lineStarts, start),
    })
    prevKind = name
    kind = scanner.scan()
  }
  return tokens
}

const CALL_MEMBER_RULES = new Map<string, string>([
  ['boundingBox', RULE_BOUNDING_BOX],
  ['getBoundingClientRect', RULE_BOUNDING_BOX],
  ['waitForTimeout', RULE_WAIT_FOR_TIMEOUT],
])

function isSelectorValue(value: string): boolean {
  return value.startsWith('.') || value.startsWith('#') || value.includes('data-testid')
}

function isBannedSelectorArg(arg: Token | undefined): boolean {
  return (arg?.kind === 'StringLiteral' || arg?.kind === 'NoSubstitutionTemplateLiteral') && isSelectorValue(arg.value)
}

function afterOptionalTypeArgs(tokens: Token[], i: number): number {
  if (tokens[i]?.kind !== 'LessThanToken') return i
  let depth = 0
  const cap = Math.min(tokens.length, i + 400)
  for (let j = i; j < cap; j++) {
    const kind = tokens[j].kind
    if (kind === 'LessThanToken') depth++
    else if (kind === 'GreaterThanToken') depth--
    else if (kind === 'GreaterThanGreaterThanToken') depth -= 2
    else if (kind === 'GreaterThanGreaterThanGreaterThanToken') depth -= 3
    else if (kind === 'SemicolonToken' || kind === 'OpenBraceToken') return -1
    if (depth <= 0) return j + 1
  }
  return -1
}

function callParenIndexAfter(tokens: Token[], i: number): number {
  const j = afterOptionalTypeArgs(tokens, i)
  return j >= 0 && tokens[j]?.kind === 'OpenParenToken' ? j : -1
}

function isCallAfter(tokens: Token[], i: number): boolean {
  return callParenIndexAfter(tokens, i) >= 0
}

function dotMemberEnd(tokens: Token[], i: number, name: string): number {
  const dot = tokens[i]?.kind
  if (dot === 'DotToken' || dot === 'QuestionDotToken') {
    const member = tokens[i + 1]
    if (member?.kind === 'Identifier' && member.text === name) return i + 2
  }
  return -1
}

function computedMemberEnd(tokens: Token[], i: number, name: string): number {
  let j = i
  if (tokens[j]?.kind === 'QuestionDotToken') j++
  if (
    tokens[j]?.kind === 'OpenBracketToken' &&
    tokens[j + 1]?.kind === 'StringLiteral' &&
    tokens[j + 1]?.value === name &&
    tokens[j + 2]?.kind === 'CloseBracketToken'
  )
    return j + 3
  return -1
}

function collectImportViolation(tokens: Token[], importIndex: number): {line: number; rule: string} | null {
  const after = tokens[importIndex + 1]
  if (!after || after.kind === 'OpenParenToken' || after.kind === 'DotToken') return null
  let depth = 0
  let sawNamespaceStar = false
  let expectBinding = false
  let moduleValue: string | undefined
  for (let index = importIndex + 1; index < tokens.length; index++) {
    const token = tokens[index]
    if (token.kind === 'FromKeyword') {
      const specifier = tokens[index + 1]
      if (specifier && specifier.kind === 'StringLiteral') moduleValue = specifier.value
      break
    }
    if (token.kind === 'SemicolonToken' || token.kind === 'ImportKeyword') break
    if (token.kind === 'OpenBraceToken') depth++
    else if (token.kind === 'CloseBraceToken') depth--
    else if (token.kind === 'AsteriskToken') sawNamespaceStar = true
    else if (token.kind === 'Identifier' && token.text === 'expect') {
      const prev = tokens[index - 1]
      const next = tokens[index + 1]
      if (depth > 0 && prev && (prev.kind === 'OpenBraceToken' || prev.kind === 'CommaToken')) {
        expectBinding = true
      } else if (
        depth === 0 &&
        prev &&
        (prev.kind === 'ImportKeyword' || prev.kind === 'TypeKeyword') &&
        next &&
        (next.kind === 'CommaToken' || next.kind === 'FromKeyword')
      ) {
        expectBinding = true
      }
    }
  }
  if (moduleValue === undefined) return null
  if (expectBinding && moduleValue !== 'playwright/test')
    return {line: tokens[importIndex].line, rule: RULE_EXPECT_IMPORT}
  if (sawNamespaceStar && moduleValue === 'vitest') return {line: tokens[importIndex].line, rule: RULE_EXPECT_IMPORT}
  return null
}

export function scanSource(fileName: string, source: string): Violation[] {
  const lineStarts = computeLineStarts(source)
  const tokens = tokenize(source, lineStarts)
  const violations: Violation[] = []
  const seen = new Set<string>()
  const record = (line: number, rule: string): void => {
    const key = `${line}|${rule}`
    if (seen.has(key)) return
    seen.add(key)
    violations.push({file: fileName, line, rule, text: lineTextOf(source, lineStarts, line)})
  }

  for (let index = 0; index < tokens.length; index++) {
    const token = tokens[index]
    const next = tokens[index + 1]
    const prev = tokens[index - 1]

    if (token.kind === 'Identifier' && token.text === 'expect') {
      const dotEnd = dotMemberEnd(tokens, index + 1, 'poll')
      const memberEnd = dotEnd >= 0 ? dotEnd : computedMemberEnd(tokens, index + 1, 'poll')
      if (memberEnd >= 0 && isCallAfter(tokens, memberEnd)) record(token.line, RULE_EXPECT_POLL)
    }

    if (
      token.kind === 'Identifier' &&
      CALL_MEMBER_RULES.has(token.text) &&
      (prev?.kind === 'DotToken' || prev?.kind === 'QuestionDotToken') &&
      isCallAfter(tokens, index + 1)
    ) {
      record(token.line, CALL_MEMBER_RULES.get(token.text) as string)
    }
    if (
      token.kind === 'StringLiteral' &&
      CALL_MEMBER_RULES.has(token.value) &&
      prev?.kind === 'OpenBracketToken' &&
      next?.kind === 'CloseBracketToken' &&
      isCallAfter(tokens, index + 2)
    ) {
      record(token.line, CALL_MEMBER_RULES.get(token.value) as string)
    }

    if (token.kind === 'Identifier' && token.text === 'getByTestId' && isCallAfter(tokens, index + 1)) {
      record(token.line, RULE_BANNED_SELECTOR)
    }
    if (
      token.kind === 'StringLiteral' &&
      token.value === 'getByTestId' &&
      prev?.kind === 'OpenBracketToken' &&
      next?.kind === 'CloseBracketToken' &&
      isCallAfter(tokens, index + 2)
    ) {
      record(token.line, RULE_BANNED_SELECTOR)
    }

    if (token.kind === 'Identifier' && token.text === 'locator') {
      const paren = callParenIndexAfter(tokens, index + 1)
      if (paren >= 0 && isBannedSelectorArg(tokens[paren + 1])) record(token.line, RULE_BANNED_SELECTOR)
    }
    if (
      token.kind === 'StringLiteral' &&
      token.value === 'locator' &&
      prev?.kind === 'OpenBracketToken' &&
      next?.kind === 'CloseBracketToken'
    ) {
      const paren = callParenIndexAfter(tokens, index + 2)
      if (paren >= 0 && isBannedSelectorArg(tokens[paren + 1])) record(token.line, RULE_BANNED_SELECTOR)
    }

    if (token.kind === 'ImportKeyword') {
      const importViolation = collectImportViolation(tokens, index)
      if (importViolation) record(importViolation.line, importViolation.rule)
    }
  }

  return violations
}

function collectFiles(dir: string): string[] {
  return readdirSync(dir, {withFileTypes: true}).flatMap((entry) => {
    const full = join(dir, entry.name)
    if (entry.isDirectory()) return collectFiles(full)
    if (entry.isFile() && entry.name.endsWith('.ts')) return [full]
    return []
  })
}

function runGate(): void {
  const files = collectFiles(e2eDir)
  const violations: Violation[] = []

  for (const file of files) {
    const relative = file.slice(repoRoot.length + 1)
    const source = readFileSync(file, 'utf8')
    for (const violation of scanSource(relative, source)) {
      if (isSanctioned(relative, violation.line, violation.rule)) continue
      violations.push(violation)
    }
  }

  violations.sort((a, b) => (a.file === b.file ? a.line - b.line : a.file.localeCompare(b.file)))

  if (violations.length > 0) {
    for (const violation of violations) {
      console.error(`FAIL ${violation.file}:${violation.line} ${violation.rule}`)
      console.error(`     ${violation.text.trim()}`)
    }
    console.error(`${violations.length} e2e contract violation(s) across ${files.length} file(s)`)
    process.exitCode = 1
  } else {
    console.log(`e2e contract gate passed across ${files.length} file(s)`)
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) runGate()
