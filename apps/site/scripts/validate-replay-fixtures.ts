import {readdir, readFile} from 'node:fs/promises'
import {dirname, join, relative, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'
import {hashTree, validateFixture, type ReplayFixture} from '@napl-lang/editor/replay'
import {REQUIRED_CONTRACT_VERSION} from './replay-contract.ts'

const here = dirname(fileURLToPath(import.meta.url))
const siteRoot = resolve(here, '..')
const contentDir = process.env.TUTORIAL_CONTENT_DIR ?? join(siteRoot, 'content/tutorial')
const previewDir = join(siteRoot, 'src/fixtures/replay')

export interface FixtureReport {
  ok: boolean
  summary: string
  failures: string[]
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value)

const extractFixture = (raw: unknown): ReplayFixture => {
  if (isRecord(raw) && isRecord(raw.fixture) && Array.isArray(raw.fixture.edges)) {
    return raw.fixture as unknown as ReplayFixture
  }
  return raw as ReplayFixture
}

const collectContentFixtures = async (): Promise<string[]> => {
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

const validateOne = async (path: string, failures: string[]): Promise<void> => {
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
}

export const validateReplayFixtures = async (): Promise<FixtureReport> => {
  const paths = [...(await collectContentFixtures()), ...(await collectPreviewFixtures())]
  const failures: string[] = []
  for (const path of paths) await validateOne(path, failures)
  const ok = failures.length === 0
  const summary = ok
    ? `validated ${paths.length} replay fixture(s) against contract ${REQUIRED_CONTRACT_VERSION}; all deterministic`
    : `replay fixture validation found ${failures.length} issue(s)`
  return {ok, summary, failures}
}

const main = async (): Promise<void> => {
  const report = await validateReplayFixtures()
  process.stdout.write(`${report.summary}\n`)
  for (const failure of report.failures) process.stdout.write(`${failure}\n`)
  if (!report.ok) process.exit(1)
}

if (process.argv[1] && fileURLToPath(import.meta.url) === resolve(process.argv[1])) {
  void main()
}
