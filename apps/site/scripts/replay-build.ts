import {
  runTraceValidation,
  validateFixture,
  type CanonicalTrace,
  type CheckDiagnostic,
  type CheckTraceSpec,
  type DeriveFn,
  type DerivedPromptState,
  type ReplayCommandId,
  type ReplayFixture,
  type TraceStep,
  type TutorialCheck,
} from '@napl-lang/editor/replay'
import {parse as parseYaml} from 'yaml'
import {REQUIRED_CONTRACT_VERSION} from './replay-contract.ts'

export interface ReplayCheckPlan {
  checkId: string
  step: number
  invalidator: TraceStep
}

export interface ReplayTraceDoc {
  trace: CanonicalTrace
  checkPlans: ReplayCheckPlan[]
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value)

const COMMAND_IDS: readonly ReplayCommandId[] = ['gen', 'gen-force', 'reconcile']

const isTraceStep = (value: unknown): value is TraceStep => {
  if (!isRecord(value)) return false
  if (value.kind === 'mutate') return isRecord(value.files)
  if (value.kind === 'command') {
    return (
      typeof value.commandId === 'string' &&
      (COMMAND_IDS as readonly string[]).includes(value.commandId) &&
      isRecord(value.args) &&
      typeof value.args.target === 'string'
    )
  }
  if (value.kind === 'select') return value.selection === null || isRecord(value.selection)
  return false
}

export const parseReplayTraceDoc = (raw: unknown, where: string): ReplayTraceDoc => {
  if (!isRecord(raw)) throw new Error(`${where}: trace document must be an object`)
  const trace = raw.trace
  if (!isRecord(trace) || !Array.isArray(trace.steps) || !trace.steps.every(isTraceStep)) {
    throw new Error(`${where}: trace.steps must be an array of trace steps`)
  }
  if (!Array.isArray(raw.checkPlans)) throw new Error(`${where}: checkPlans must be an array`)
  const checkPlans: ReplayCheckPlan[] = raw.checkPlans.map((plan, index) => {
    if (
      !isRecord(plan) ||
      typeof plan.checkId !== 'string' ||
      typeof plan.step !== 'number' ||
      !isTraceStep(plan.invalidator)
    ) {
      throw new Error(`${where}: checkPlans[${index}] is malformed`)
    }
    return {checkId: plan.checkId, step: plan.step, invalidator: plan.invalidator}
  })
  return {trace: {steps: trace.steps as TraceStep[]}, checkPlans}
}

const frontmatterBlock = (content: string): Record<string, unknown> | null => {
  const match = /^---\r?\n([\s\S]*?)\r?\n---/.exec(content)
  if (!match) return null
  try {
    const parsed: unknown = parseYaml(match[1] ?? '')
    return isRecord(parsed) ? parsed : null
  } catch {
    return null
  }
}

const promptOf = (files: Record<string, string>): string | null => {
  const names = Object.keys(files)
  const prompt = names.find((name) => name.endsWith('.napl') || name.endsWith('.\u{1F9D1}'))
  const chosen = prompt ?? names[0]
  return chosen ? (files[chosen] ?? null) : null
}

export type DiagnoseFn = (content: string) => CheckDiagnostic[]

export const makeReplayDerive = (diagnose: DiagnoseFn): DeriveFn => {
  return (files: Record<string, string>): DerivedPromptState => {
    const prompt = promptOf(files)
    return {
      diagnostics: prompt === null ? [] : diagnose(prompt),
      frontmatter: prompt === null ? null : frontmatterBlock(prompt),
      mapl: [],
    }
  }
}

export interface ReplayLessonInput {
  fixture: ReplayFixture
  checks: TutorialCheck[]
  traceDoc: ReplayTraceDoc
}

export const validateReplayLesson = (input: ReplayLessonInput, derive: DeriveFn, where: string): void => {
  const validation = validateFixture(input.fixture, {requiredContractVersion: REQUIRED_CONTRACT_VERSION})
  if (!validation.valid) {
    const detail = validation.issues.map((issue) => `${issue.where}: ${issue.message}`).join('\n')
    throw new Error(`${where}: replay fixture is invalid\n${detail}`)
  }

  const planById = new Map(input.traceDoc.checkPlans.map((plan) => [plan.checkId, plan]))
  const specs: CheckTraceSpec[] = input.checks.map((check) => {
    const plan = planById.get(check.id)
    if (!plan) {
      throw new Error(`${where}: replay check "${check.id}" has no trace plan (step + invalidator required)`)
    }
    return {check, step: plan.step, invalidator: plan.invalidator}
  })

  const report = runTraceValidation(input.fixture, input.traceDoc.trace, specs, derive)
  if (!report.ok) {
    const lines: string[] = [...report.unmatchedCommands]
    for (const item of report.reports) {
      if (!item.ok && item.detail) lines.push(item.detail)
    }
    throw new Error(`${where}: replay trace validation failed\n${lines.join('\n')}`)
  }
}
