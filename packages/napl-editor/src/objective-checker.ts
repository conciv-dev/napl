import {z} from 'zod'
import type {AttributionRecord, WorkflowActionId} from './replay-fixture.ts'

export type {WorkflowActionId, AttributionRecord} from './replay-fixture.ts'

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

export interface ReplayPlayedEdge {
  edgeId: string
  commandId: string
  targetNodeId: string
  actionId?: WorkflowActionId
}

export interface ReplayCheckState {
  startNodeId: string
  currentNodeId: string
  played: ReplayPlayedEdge[]
}

export interface AttributionSelection {
  generatedRangeId: string
  promptSentenceId: string
  genId: string
}

export interface CheckInput {
  files: Record<string, string>
  diagnostics: CheckDiagnostic[]
  frontmatter: Record<string, unknown> | null
  mapl: Array<{kind: string}>
  lastRun: CheckLastRun | null
  editedSinceSolve: boolean
  replay?: ReplayCheckState | null
  selection?: AttributionSelection | null
  attributions?: AttributionRecord[]
}

export interface CheckResult {
  id: string
  label: string
  pass: boolean
}

export const tutorialCheckSchema = z.discriminatedUnion('kind', [
  z.object({
    kind: z.literal('no-diagnostic'),
    id: z.string(),
    label: z.string(),
    code: z.string().optional(),
    severity: z.enum(['error', 'warning', 'info']).optional(),
  }),
  z.object({
    kind: z.literal('has-diagnostic'),
    id: z.string(),
    label: z.string(),
    code: z.string(),
    severity: z.enum(['error', 'warning', 'info']).optional(),
  }),
  z.object({
    kind: z.literal('frontmatter-key'),
    id: z.string(),
    label: z.string(),
    key: z.string(),
    present: z.boolean().optional(),
    equals: z.string().optional(),
    contains: z.string().optional(),
  }),
  z.object({kind: z.literal('test-count'), id: z.string(), label: z.string(), min: z.number().int()}),
  z.object({
    kind: z.literal('prompt-contains'),
    id: z.string(),
    label: z.string(),
    pattern: z.string(),
    target: z.string().optional(),
  }),
  z.object({
    kind: z.literal('generation-ran'),
    id: z.string(),
    label: z.string(),
    engine: z.enum(['replay', 'live']).optional(),
  }),
  z.object({kind: z.literal('mapl-entry'), id: z.string(), label: z.string(), maplKind: z.string()}),
  z.object({kind: z.literal('edited-since-solve'), id: z.string(), label: z.string()}),
  z.object({kind: z.literal('replay-node'), id: z.string(), label: z.string(), nodeId: z.string()}),
  z.object({
    kind: z.literal('replay-sequence'),
    id: z.string(),
    label: z.string(),
    steps: z.array(z.array(z.string()).min(1)).min(1),
  }),
  z.object({
    kind: z.literal('attribution-selected'),
    id: z.string(),
    label: z.string(),
    generatedRangeId: z.string(),
    promptSentenceId: z.string(),
    genId: z.string(),
  }),
  z.object({
    kind: z.literal('workflow-action'),
    id: z.string(),
    label: z.string(),
    actionId: z.enum(['reconcile-amend', 'drift-discard']),
  }),
])

export type TutorialCheck = z.infer<typeof tutorialCheckSchema>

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

const passReplayNode = (check: CheckOf<'replay-node'>, input: CheckInput): boolean => {
  const replay = input.replay
  if (!replay) return false
  if (replay.currentNodeId !== check.nodeId) return false
  return check.nodeId === replay.startNodeId || replay.played.some((edge) => edge.targetNodeId === check.nodeId)
}

const passReplaySequence = (check: CheckOf<'replay-sequence'>, input: CheckInput): boolean => {
  const replay = input.replay
  if (!replay || check.steps.length === 0) return false
  let cursor = 0
  let lastTarget: string | null = null
  for (const group of check.steps) {
    let matched = false
    while (cursor < replay.played.length) {
      const edge = replay.played[cursor]
      cursor += 1
      if (edge && group.includes(edge.edgeId)) {
        matched = true
        lastTarget = edge.targetNodeId
        break
      }
    }
    if (!matched) return false
  }
  return lastTarget !== null && lastTarget === replay.currentNodeId
}

const passAttributionSelected = (check: CheckOf<'attribution-selected'>, input: CheckInput): boolean => {
  const selection = input.selection
  if (!selection) return false
  if (
    selection.generatedRangeId !== check.generatedRangeId ||
    selection.promptSentenceId !== check.promptSentenceId ||
    selection.genId !== check.genId
  ) {
    return false
  }
  const replay = input.replay
  if (!replay) return false
  const records = input.attributions ?? []
  return records.some(
    (record) =>
      record.genId === selection.genId &&
      record.generatedRangeId === selection.generatedRangeId &&
      record.promptSentenceId === selection.promptSentenceId &&
      record.nodeId === replay.currentNodeId,
  )
}

const passWorkflowAction = (check: CheckOf<'workflow-action'>, input: CheckInput): boolean => {
  const replay = input.replay
  if (!replay) return false
  return replay.played.some((edge) => edge.actionId === check.actionId && edge.targetNodeId === replay.currentNodeId)
}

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
    case 'replay-node':
      return passReplayNode(check, input)
    case 'replay-sequence':
      return passReplaySequence(check, input)
    case 'attribution-selected':
      return passAttributionSelected(check, input)
    case 'workflow-action':
      return passWorkflowAction(check, input)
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
