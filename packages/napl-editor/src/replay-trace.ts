import {
  runCheck,
  type AttributionSelection,
  type CheckDiagnostic,
  type CheckInput,
  type TutorialCheck,
} from './objective-checker.ts'
import {createReplayPlayer, type CommandOutcome, type ReplayPlayer} from './replay-player.ts'
import type {AttributionRecord, CommandArgs, RawPatch, ReplayCommandId, ReplayFixture} from './replay-fixture.ts'

export interface TraceMutate {
  kind: 'mutate'
  files: RawPatch
}

export interface TraceCommand {
  kind: 'command'
  commandId: ReplayCommandId
  args: CommandArgs
}

export interface TraceSelect {
  kind: 'select'
  selection: AttributionSelection | null
}

export type TraceStep = TraceMutate | TraceCommand | TraceSelect

export interface CanonicalTrace {
  steps: TraceStep[]
}

export interface CheckTraceSpec {
  check: TutorialCheck
  step: number
  invalidator: TraceStep
}

export interface DerivedPromptState {
  diagnostics: CheckDiagnostic[]
  frontmatter: Record<string, unknown> | null
  mapl: Array<{kind: string}>
}

export type DeriveFn = (files: Record<string, string>) => DerivedPromptState

interface Session {
  player: ReplayPlayer
  selection: AttributionSelection | null
  ran: boolean
  lastOutcome: CommandOutcome | null
  attributions: AttributionRecord[]
}

const freshSession = (fixture: ReplayFixture): Session => ({
  player: createReplayPlayer(fixture),
  selection: null,
  ran: false,
  lastOutcome: null,
  attributions: fixture.attributions,
})

const applyStep = (session: Session, step: TraceStep): void => {
  switch (step.kind) {
    case 'mutate':
      session.player.mutate(step.files)
      session.selection = null
      break
    case 'command':
      session.lastOutcome = session.player.runCommand(step.commandId, step.args)
      session.ran = true
      session.selection = null
      break
    case 'select':
      session.selection = step.selection
      break
  }
}

const buildInput = (session: Session, derive: DeriveFn): CheckInput => {
  const files = session.player.files()
  const derived = derive(files)
  return {
    files,
    diagnostics: derived.diagnostics,
    frontmatter: derived.frontmatter,
    mapl: derived.mapl,
    lastRun: session.ran ? {engine: 'replay', completed: true} : null,
    editedSinceSolve: true,
    replay: {
      startNodeId: session.player.startNodeId,
      currentNodeId: session.player.currentNodeId(),
      played: session.player.played(),
    },
    selection: session.selection,
    attributions: session.attributions,
  }
}

const playUpTo = (fixture: ReplayFixture, trace: CanonicalTrace, count: number): Session => {
  const session = freshSession(fixture)
  for (let index = 0; index < count && index < trace.steps.length; index += 1) {
    applyStep(session, trace.steps[index] as TraceStep)
  }
  return session
}

export interface TraceCheckReport {
  checkId: string
  passedAtStep: boolean
  failedAfterInvalidator: boolean
  ok: boolean
  detail: string | null
}

export interface TraceReport {
  ok: boolean
  reports: TraceCheckReport[]
  unmatchedCommands: string[]
}

export const runTraceValidation = (
  fixture: ReplayFixture,
  trace: CanonicalTrace,
  specs: CheckTraceSpec[],
  derive: DeriveFn,
): TraceReport => {
  const unmatchedCommands: string[] = []
  const fullRun = freshSession(fixture)
  trace.steps.forEach((step, index) => {
    applyStep(fullRun, step)
    if (step.kind === 'command' && fullRun.lastOutcome && !fullRun.lastOutcome.matched) {
      unmatchedCommands.push(`step ${index + 1}: ${step.commandId} did not match any recorded edge`)
    }
  })

  const reports: TraceCheckReport[] = specs.map((spec) => {
    const atStep = playUpTo(fixture, trace, spec.step)
    const passInput = buildInput(atStep, derive)
    const passedAtStep = runCheck(spec.check, passInput).pass

    const invalidated = playUpTo(fixture, trace, spec.step)
    applyStep(invalidated, spec.invalidator)
    const failInput = buildInput(invalidated, derive)
    const failedAfterInvalidator = !runCheck(spec.check, failInput).pass

    const ok = passedAtStep && failedAfterInvalidator
    let detail: string | null = null
    if (!passedAtStep) detail = `check "${spec.check.id}" does not pass at step ${spec.step}`
    else if (!failedAfterInvalidator)
      detail = `invalidator does not break check "${spec.check.id}" at step ${spec.step}`

    return {checkId: spec.check.id, passedAtStep, failedAfterInvalidator, ok, detail}
  })

  const ok = unmatchedCommands.length === 0 && reports.every((report) => report.ok)
  return {ok, reports, unmatchedCommands}
}
