import {readdir, readFile} from 'node:fs/promises'
import {dirname, join, relative, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'
import {
  hashTree,
  validateFixture,
  type FixtureEdge,
  type NormalizedTree,
  type ReplayFixture,
} from '@napl-lang/editor/replay'
import {REQUIRED_CONTRACT_VERSION} from './replay-contract.ts'

const here = dirname(fileURLToPath(import.meta.url))
const siteRoot = resolve(here, '../..')
const defaultContentDir = process.env.TUTORIAL_CONTENT_DIR ?? join(siteRoot, 'content/tutorial')
const previewDir = join(siteRoot, 'src/fixtures/replay')

export interface FixtureReport {
  ok: boolean
  summary: string
  failures: string[]
}

export interface StageDiagnostic {
  severity: string
  message?: string
}

export type DiagnoseFn = (content: string) => StageDiagnostic[]

const promptContentOf = (tree: NormalizedTree): string | null => {
  const paths = Object.keys(tree)
  const prompt = paths.find((path) => path.endsWith('.napl') || path.endsWith('.\u{1F9D1}'))
  const chosen = prompt ?? paths[0]
  return chosen === undefined ? null : (tree[chosen]?.content ?? null)
}

const replayEdgeDeterministicStage = (
  edge: FixtureEdge,
  inputTree: NormalizedTree,
  diagnose: DiagnoseFn,
  where: string,
): string[] => {
  const failures: string[] = []
  const prompt = promptContentOf(inputTree)
  const diagnostics = prompt === null ? [] : diagnose(prompt)
  const stageRejects = diagnostics.some((diagnostic) => diagnostic.severity === 'error')
  const recordedRejection = edge.result.class === 'error'

  if (stageRejects !== recordedRejection) {
    const reason = stageRejects
      ? diagnostics.find((diagnostic) => diagnostic.severity === 'error')?.message ?? 'a parse/frontmatter error'
      : 'no parse/frontmatter error'
    failures.push(
      `${where}: edge ${edge.edgeId}: deterministic parse/frontmatter stage re-run produced ${stageRejects ? 'a rejection' : 'a clean parse'} (${reason}), but the fixture stores result class "${edge.result.class}"`,
    )
    return failures
  }

  if (recordedRejection) {
    if (edge.targetNodeId !== edge.preCommandNodeId) {
      failures.push(
        `${where}: edge ${edge.edgeId}: a deterministic rejection must leave the tree unchanged, but targetNodeId differs from preCommandNodeId`,
      )
    }
    if (edge.result.exitCode === 0) {
      failures.push(`${where}: edge ${edge.edgeId}: a deterministic rejection must record a non-zero exit code`)
    }
    if (edge.result.stderr === '') {
      failures.push(`${where}: edge ${edge.edgeId}: a deterministic rejection must record its diagnostic on stderr`)
    }
    if (edge.result.stdout !== '') {
      failures.push(
        `${where}: edge ${edge.edgeId}: a deterministic rejection precedes any model call, so it must carry no model reply on stdout`,
      )
    }
    return failures
  }

  if (edge.result.class === 'noop' && edge.targetNodeId !== edge.preCommandNodeId) {
    failures.push(
      `${where}: edge ${edge.edgeId}: a no-op transition must leave the tree unchanged, but targetNodeId differs from preCommandNodeId`,
    )
  }
  return failures
}

export const deterministicStageReplay = (
  fixture: ReplayFixture,
  diagnose: DiagnoseFn,
  where = 'fixture',
): string[] => {
  const treeByNodeId = new Map(fixture.nodes.map((node) => [node.nodeId, node.tree]))
  const failures: string[] = []
  for (const edge of fixture.edges) {
    const inputTree = treeByNodeId.get(edge.preCommandNodeId)
    if (inputTree === undefined) continue
    failures.push(...replayEdgeDeterministicStage(edge, inputTree, diagnose, where))
  }
  return failures
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value)

const extractFixture = (raw: unknown): ReplayFixture => {
  if (isRecord(raw) && isRecord(raw.fixture) && Array.isArray(raw.fixture.edges)) {
    return raw.fixture as unknown as ReplayFixture
  }
  return raw as ReplayFixture
}

const collectContentFixtures = async (contentDir: string): Promise<string[]> => {
  let dirs
  try {
    dirs = await readdir(contentDir, {withFileTypes: true})
  } catch {
    return []
  }
  const paths: string[] = []
  for (const dir of dirs) {
    if (!dir.isDirectory()) continue
    const fixturePath = join(contentDir, dir.name, 'replay/fixture.json')
    try {
      await readFile(fixturePath)
      paths.push(fixturePath)
    } catch {}
  }
  return paths
}

const collectPreviewFixtures = async (): Promise<string[]> => {
  let entries
  try {
    entries = await readdir(previewDir, {withFileTypes: true})
  } catch {
    return []
  }
  return entries
    .filter((entry) => entry.isFile() && entry.name.endsWith('.json'))
    .map((entry) => join(previewDir, entry.name))
}

const nodeContentAddressesHold = (fixture: ReplayFixture): string | null => {
  for (const node of fixture.nodes) {
    if (hashTree(node.tree) !== node.nodeId) {
      return `node ${node.nodeId} is not a content address of its tree`
    }
  }
  return null
}

const validateOne = async (path: string, failures: string[], diagnose: DiagnoseFn | undefined): Promise<void> => {
  const rel = relative(siteRoot, path)
  let fixture: ReplayFixture
  try {
    fixture = extractFixture(JSON.parse(await readFile(path, 'utf8')))
  } catch (error) {
    failures.push(`${rel}: not valid JSON (${error instanceof Error ? error.message : String(error)})`)
    return
  }
  const result = validateFixture(fixture, {requiredContractVersion: REQUIRED_CONTRACT_VERSION})
  for (const issue of result.issues) failures.push(`${rel}: ${issue.where}: ${issue.message}`)
  const addressIssue = nodeContentAddressesHold(fixture)
  if (addressIssue) failures.push(`${rel}: ${addressIssue}`)
  if (diagnose !== undefined) failures.push(...deterministicStageReplay(fixture, diagnose, rel))
}

export const validateReplayFixtures = async (
  options: {contentDir?: string; diagnose?: DiagnoseFn} = {},
): Promise<FixtureReport> => {
  const contentDir = options.contentDir ?? defaultContentDir
  const paths = [...(await collectContentFixtures(contentDir)), ...(await collectPreviewFixtures())]
  const failures: string[] = []
  for (const path of paths) await validateOne(path, failures, options.diagnose)
  const ok = failures.length === 0
  const stage = options.diagnose === undefined ? 'structure and hashes' : 'structure, hashes, and deterministic-stage re-run'
  const summary = ok
    ? `validated ${paths.length} replay fixture(s) against contract ${REQUIRED_CONTRACT_VERSION} (${stage}); all deterministic`
    : `replay fixture validation found ${failures.length} issue(s)`
  return {ok, summary, failures}
}
