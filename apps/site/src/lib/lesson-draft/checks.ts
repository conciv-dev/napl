import {runChecks, type CheckInput, type CheckResult, type TutorialCheck} from '@napl-lang/editor'
import {parse as parseYaml} from 'yaml'
import {parseFrontmatterDiagnostics} from '../napl-wasm.browser'
import {editedSinceSolve} from './controller-core'

const isRecord = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value)

const parseFrontmatterBlock = (content: string): Record<string, unknown> | null => {
  const match = /^---\r?\n([\s\S]*?)\r?\n---/.exec(content)
  if (!match) return null
  try {
    const parsed: unknown = parseYaml(match[1] ?? '')
    return isRecord(parsed) ? parsed : null
  } catch {
    return null
  }
}

export interface ComputeChecksInput {
  readonly files: Readonly<Record<string, string>>
  readonly checks: readonly TutorialCheck[]
  readonly promptName: string
  readonly solution: Readonly<Record<string, string>>
  readonly solved: boolean
  readonly wasmReady: boolean
}

export function computeCheckResults(input: ComputeChecksInput): CheckResult[] {
  if (!input.wasmReady) return input.checks.map((check) => ({id: check.id, label: check.label, pass: false}))
  const promptContent = input.files[input.promptName] ?? ''
  const checkInput: CheckInput = {
    files: {...input.files},
    diagnostics: parseFrontmatterDiagnostics(promptContent),
    frontmatter: parseFrontmatterBlock(promptContent),
    mapl: [],
    lastRun: null,
    editedSinceSolve: editedSinceSolve(input.files, input.solution, input.solved),
  }
  return runChecks([...input.checks], checkInput)
}
