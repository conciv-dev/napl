export type CheckSeverity = 'error' | 'warning' | 'info'

export interface CheckDiagnostic {
  message: string
  line: number
  severity: CheckSeverity
}

export interface CheckLastRun {
  engine: 'replay' | 'live'
  completed: boolean
}

export interface CheckInput {
  files: Record<string, string>
  diagnostics: CheckDiagnostic[]
  frontmatter: Record<string, unknown> | null
  mapl: Array<{kind: string}>
  lastRun: CheckLastRun | null
  editedSinceSolve: boolean
}

export interface CheckResult {
  id: string
  label: string
  pass: boolean
}

export type TutorialCheck =
  | {kind: 'no-diagnostic'; id: string; label: string; code?: string; severity?: CheckSeverity}
  | {kind: 'has-diagnostic'; id: string; label: string; code: string; severity?: CheckSeverity}
  | {
      kind: 'frontmatter-key'
      id: string
      label: string
      key: string
      present?: boolean
      equals?: string
      contains?: string
    }
  | {kind: 'test-count'; id: string; label: string; min: number}
  | {kind: 'prompt-contains'; id: string; label: string; pattern: string; target?: string}
  | {kind: 'generation-ran'; id: string; label: string; engine?: 'replay' | 'live'}
  | {kind: 'mapl-entry'; id: string; label: string; maplKind: string}
  | {kind: 'edited-since-solve'; id: string; label: string}

export type CheckKind = TutorialCheck['kind']

const DIAGNOSTIC_CODES: Record<string, RegExp> = {
  'frontmatter-invalid': /invalid YAML frontmatter/i,
  'frontmatter-missing': /missing YAML frontmatter/i,
  'module-empty': /module must not be empty/i,
  drift: /drift|changed since last gen/i,
}

const diagnosticMatchesCode = (diagnostic: CheckDiagnostic, code: string): boolean => {
  const known = DIAGNOSTIC_CODES[code]
  if (known) return known.test(diagnostic.message)
  return diagnostic.message.toLowerCase().includes(code.toLowerCase())
}

const diagnosticMatches = (
  diagnostic: CheckDiagnostic,
  code: string | undefined,
  severity: CheckSeverity | undefined,
): boolean => {
  if (severity && diagnostic.severity !== severity) return false
  if (code && !diagnosticMatchesCode(diagnostic, code)) return false
  return true
}

const resolvePromptFile = (files: Record<string, string>, target: string | undefined): string | null => {
  if (target) return files[target] ?? null
  const names = Object.keys(files)
  const prompt = names.find((name) => name.endsWith('.napl') || name.endsWith('.🧑'))
  const chosen = prompt ?? names[0]
  return chosen ? (files[chosen] ?? null) : null
}

const bodyOf = (content: string): string => content.replace(/^---\r?\n[\s\S]*?\r?\n---\r?\n?/, '')

const valueContains = (value: unknown, needle: string): boolean => {
  if (Array.isArray(value)) return value.some((item) => String(item) === needle)
  if (value == null) return false
  return String(value).includes(needle)
}

type CheckOf<K extends CheckKind> = Extract<TutorialCheck, {kind: K}>

const passNoDiagnostic = (check: CheckOf<'no-diagnostic'>, input: CheckInput): boolean =>
  !input.diagnostics.some((diagnostic) => diagnosticMatches(diagnostic, check.code, check.severity))

const passHasDiagnostic = (check: CheckOf<'has-diagnostic'>, input: CheckInput): boolean =>
  input.diagnostics.some((diagnostic) => diagnosticMatches(diagnostic, check.code, check.severity))

const passFrontmatterKey = (check: CheckOf<'frontmatter-key'>, input: CheckInput): boolean => {
  const frontmatter = input.frontmatter
  if (!frontmatter || !Object.prototype.hasOwnProperty.call(frontmatter, check.key)) return false
  const value = frontmatter[check.key]
  if (check.equals !== undefined) return String(value) === check.equals
  if (check.contains !== undefined) return valueContains(value, check.contains)
  return value !== undefined && value !== null && value !== ''
}

const passTestCount = (check: CheckOf<'test-count'>, input: CheckInput): boolean => {
  const tests = input.frontmatter?.tests
  return Array.isArray(tests) && tests.length >= check.min
}

const passPromptContains = (check: CheckOf<'prompt-contains'>, input: CheckInput): boolean => {
  const content = resolvePromptFile(input.files, check.target)
  if (content === null) return false
  try {
    return new RegExp(check.pattern).test(bodyOf(content))
  } catch {
    return false
  }
}

const passGenerationRan = (check: CheckOf<'generation-ran'>, input: CheckInput): boolean => {
  const run = input.lastRun
  return run !== null && run.completed && (!check.engine || run.engine === check.engine)
}

const passMaplEntry = (check: CheckOf<'mapl-entry'>, input: CheckInput): boolean =>
  input.mapl.some((entry) => entry.kind === check.maplKind)

const evaluate = (check: TutorialCheck, input: CheckInput): boolean => {
  switch (check.kind) {
    case 'no-diagnostic':
      return passNoDiagnostic(check, input)
    case 'has-diagnostic':
      return passHasDiagnostic(check, input)
    case 'frontmatter-key':
      return passFrontmatterKey(check, input)
    case 'test-count':
      return passTestCount(check, input)
    case 'prompt-contains':
      return passPromptContains(check, input)
    case 'generation-ran':
      return passGenerationRan(check, input)
    case 'mapl-entry':
      return passMaplEntry(check, input)
    case 'edited-since-solve':
      return input.editedSinceSolve
  }
}

export const runCheck = (check: TutorialCheck, input: CheckInput): CheckResult => ({
  id: check.id,
  label: check.label,
  pass: evaluate(check, input),
})

export const runChecks = (checks: TutorialCheck[], input: CheckInput): CheckResult[] =>
  checks.map((check) => runCheck(check, input))

export const allPass = (results: CheckResult[]): boolean => results.every((result) => result.pass)
