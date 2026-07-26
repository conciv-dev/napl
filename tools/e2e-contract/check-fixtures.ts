import {readFileSync} from 'node:fs'
import {dirname, join} from 'node:path'
import process from 'node:process'
import {fileURLToPath} from 'node:url'
import {
  RULE_BANNED_SELECTOR,
  RULE_BOUNDING_BOX,
  RULE_EXPECT_IMPORT,
  RULE_EXPECT_POLL,
  RULE_WAIT_FOR_TIMEOUT,
  scanSource,
} from './check-e2e-contract.ts'

type Expectation = {fixture: string; expected: string[]}

const fixturesDir = join(dirname(fileURLToPath(import.meta.url)), 'fixtures')

const EXPECTATIONS: Expectation[] = [
  {fixture: 'evasion-comment-split-poll.txt', expected: [RULE_EXPECT_POLL]},
  {fixture: 'evasion-computed-poll.txt', expected: [RULE_EXPECT_POLL]},
  {fixture: 'evasion-multiline-import.txt', expected: [RULE_EXPECT_IMPORT]},
  {fixture: 'evasion-aliased-import.txt', expected: [RULE_EXPECT_IMPORT]},
  {fixture: 'evasion-namespace-vitest.txt', expected: [RULE_EXPECT_IMPORT, RULE_EXPECT_POLL]},
  {fixture: 'evasion-computed-boundingbox.txt', expected: [RULE_BOUNDING_BOX]},
  {fixture: 'evasion-comment-split-boundingbox.txt', expected: [RULE_BOUNDING_BOX]},
  {fixture: 'positive-wait-for-timeout.txt', expected: [RULE_WAIT_FOR_TIMEOUT]},
  {fixture: 'positive-get-bounding-client-rect.txt', expected: [RULE_BOUNDING_BOX]},
  {fixture: 'positive-get-by-testid.txt', expected: [RULE_BANNED_SELECTOR]},
  {fixture: 'positive-computed-get-by-testid.txt', expected: [RULE_BANNED_SELECTOR]},
  {fixture: 'positive-locator-string.txt', expected: [RULE_BANNED_SELECTOR]},
  {fixture: 'positive-locator-template.txt', expected: [RULE_BANNED_SELECTOR]},
  {fixture: 'positive-generic-poll.txt', expected: [RULE_EXPECT_POLL]},
  {fixture: 'positive-optional-chained.txt', expected: [RULE_EXPECT_POLL, RULE_WAIT_FOR_TIMEOUT]},
  {fixture: 'innocent-strings-and-comments.txt', expected: []},
  {fixture: 'innocent-multiline-expect.txt', expected: []},
  {fixture: 'innocent-playwright-import.txt', expected: []},
  {fixture: 'innocent-tag-locator.txt', expected: []},
  {fixture: 'innocent-regex-banned-text.txt', expected: []},
  {fixture: 'innocent-division.txt', expected: []},
  {fixture: 'innocent-template-nested-braces.txt', expected: []},
  {fixture: 'innocent-generic-call.txt', expected: []},
]

const ALL_RULES = [RULE_BOUNDING_BOX, RULE_EXPECT_POLL, RULE_WAIT_FOR_TIMEOUT, RULE_BANNED_SELECTOR, RULE_EXPECT_IMPORT]

function rulesFor(fixture: string): string[] {
  const source = readFileSync(join(fixturesDir, fixture), 'utf8')
  const found = new Set(scanSource(fixture, source).map((violation) => violation.rule))
  return ALL_RULES.filter((rule) => found.has(rule))
}

function sameSet(a: string[], b: string[]): boolean {
  const left = [...new Set(a)].sort()
  const right = [...new Set(b)].sort()
  return left.length === right.length && left.every((value, index) => value === right[index])
}

function runFixtures(): void {
  const failures: string[] = []
  for (const {fixture, expected} of EXPECTATIONS) {
    const actual = rulesFor(fixture)
    if (sameSet(actual, expected)) {
      console.log(`ok   ${fixture} -> [${actual.join(', ')}]`)
    } else {
      failures.push(`${fixture}: expected [${expected.join(', ')}] but got [${actual.join(', ')}]`)
    }
  }

  if (failures.length > 0) {
    for (const failure of failures) console.error(`FAIL ${failure}`)
    console.error(`${failures.length} fixture self-check failure(s) across ${EXPECTATIONS.length} fixture(s)`)
    process.exitCode = 1
  } else {
    console.log(`e2e contract fixtures self-check passed across ${EXPECTATIONS.length} fixture(s)`)
  }
}

runFixtures()
