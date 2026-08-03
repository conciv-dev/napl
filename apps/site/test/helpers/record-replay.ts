import {createHash} from 'node:crypto'
import {spawnSync} from 'node:child_process'
import {existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync} from 'node:fs'
import {tmpdir} from 'node:os'
import {delimiter, dirname, join, relative, resolve, sep} from 'node:path'
import {fileURLToPath} from 'node:url'
import {
  buildResult,
  canonicalizeArgs,
  DEFAULT_NORMALIZATION_EXCLUSIONS,
  edgeIdFor,
  FIXTURE_FORMAT_VERSION,
  isExcludedPath,
  nodeIdFor,
  normalizeTree,
  NORMALIZATION_VERSION,
  validateFixture,
  type AttributionRecord,
  type CommandArgs,
  type FixtureEdge,
  type FixtureNode,
  type RawTree,
  type ReplayCommandId,
  type ReplayFixture,
  type ResultClass,
  type WorkflowActionId,
} from '@napl-lang/editor'

const here = dirname(fileURLToPath(import.meta.url))
const repoRoot = resolve(here, '../../../..')
const fakeClaudeDir = join(repoRoot, 'conformance/fake-claude')
const fakeClaudeBinary = join(fakeClaudeDir, 'claude')

export interface RecipeCommandStep {
  kind: 'command'
  commandId: ReplayCommandId
  target: string
  module?: string
  fixedNow?: string
  actionId?: WorkflowActionId
}

export interface RecipeMutateStep {
  kind: 'mutate'
  files: Record<string, string | null>
}

export type RecipeStep = RecipeCommandStep | RecipeMutateStep

export interface Recipe {
  lessonId: string
  recipeId: string
  toolchainContractVersion: string
  model: {name: string}
  defaultFixedNow: string
  starter: Record<string, string>
  steps: RecipeStep[]
  attributions?: AttributionRecord[]
}

const digestFile = (path: string): string => `sha256:${createHash('sha256').update(readFileSync(path)).digest('hex')}`

const resolveBinary = (): string => {
  const override = process.env.NAPL_BIN
  if (override !== undefined && override !== '') return override
  const debug = join(repoRoot, 'rust/target/debug/napl')
  if (existsSync(debug)) return debug
  return join(repoRoot, 'rust/target/release/napl')
}

export const hasNaplBinary = (): boolean => existsSync(resolveBinary())

export const hasFakeClaudeBackend = (): boolean => existsSync(fakeClaudeBinary)

const walk = (base: string, dir: string, out: RawTree): void => {
  for (const entry of readdirSync(dir, {withFileTypes: true})) {
    const abs = join(dir, entry.name)
    const rel = relative(base, abs).split(sep).join('/')
    if (entry.isDirectory()) {
      if (entry.name === '.git') continue
      if (isExcludedPath(`${rel}/`)) continue
      walk(base, abs, out)
    } else if (entry.isFile()) {
      if (isExcludedPath(rel)) continue
      const mode = statSync(abs).mode
      out[rel] = {content: readFileSync(abs, 'utf8'), executable: (mode & 0o111) !== 0}
    }
  }
}

const snapshot = (dir: string): RawTree => {
  const tree: RawTree = {}
  walk(dir, dir, tree)
  return tree
}

const normalizeStream = (text: string, workdir: string): string => text.split(workdir).join('.').replace(/\r\n/g, '\n')

const argsFor = (step: RecipeCommandStep): CommandArgs =>
  step.module !== undefined && step.module !== '' ? {target: step.target, module: step.module} : {target: step.target}

const cliArgs = (step: RecipeCommandStep): string[] => {
  const moduleArgs = step.module !== undefined && step.module !== '' ? ['--module', step.module] : []
  switch (step.commandId) {
    case 'gen':
      return ['gen', step.target, ...moduleArgs]
    case 'gen-force':
      return ['gen', step.target, '--force', ...moduleArgs]
    case 'reconcile':
      return ['reconcile', step.target]
  }
}

interface RunOutput {
  exitCode: number
  stdout: string
  stderr: string
}

const runCli = (binary: string, args: string[], cwd: string, env: NodeJS.ProcessEnv): RunOutput => {
  const proc = spawnSync(binary, args, {cwd, env, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe']})
  if (proc.error) throw new Error(`failed to run napl ${args.join(' ')}: ${proc.error.message}`)
  return {exitCode: proc.status ?? 0, stdout: proc.stdout ?? '', stderr: proc.stderr ?? ''}
}

const applyMutation = (dir: string, files: Record<string, string | null>): void => {
  for (const [rel, value] of Object.entries(files)) {
    const abs = join(dir, rel)
    if (value === null) {
      rmSync(abs, {force: true})
      continue
    }
    mkdirSync(dirname(abs), {recursive: true})
    writeFileSync(abs, value, 'utf8')
  }
}

const classify = (exitCode: number, preNodeId: string, postNodeId: string): ResultClass => {
  if (exitCode !== 0) return 'error'
  return preNodeId === postNodeId ? 'noop' : 'ok'
}

export const recordFixture = (recipe: Recipe): ReplayFixture => {
  const binary = resolveBinary()
  if (!existsSync(binary)) throw new Error(`napl binary not found at ${binary}`)
  const binaryDigest = digestFile(binary)
  const backendDigest = digestFile(fakeClaudeBinary)

  const workdir = mkdtempSync(join(tmpdir(), 'napl-record-'))
  const harness = mkdtempSync(join(tmpdir(), 'napl-record-h-'))
  const nodeBin = dirname(process.execPath)

  try {
    const env: NodeJS.ProcessEnv = {
      ...process.env,
      PATH: `${fakeClaudeDir}${delimiter}${nodeBin}${delimiter}${process.env.PATH ?? ''}`,
      NAPL_FIXED_NOW: recipe.defaultFixedNow,
      NAPL_FAKE_CLAUDE_SCRIPT: join(harness, 'script.json'),
      NAPL_FAKE_CLAUDE_STATE: join(harness, 'state.json'),
      NAPL_FAKE_CLAUDE_CAPTURE: join(harness, 'capture'),
    }
    writeFileSync(join(harness, 'script.json'), '{}', 'utf8')

    const init = runCli(binary, ['init'], workdir, env)
    if (init.exitCode !== 0) throw new Error(`napl init failed: ${init.stderr || init.stdout}`)
    rmSync(join(workdir, 'examples'), {recursive: true, force: true})
    applyMutation(workdir, recipe.starter)

    const nodes = new Map<string, FixtureNode>()
    const ensureNode = (tree: RawTree): string => {
      const normalized = normalizeTree(tree)
      const id = nodeIdFor(tree)
      if (!nodes.has(id)) nodes.set(id, {nodeId: id, tree: normalized})
      return id
    }

    const startNodeId = ensureNode(snapshot(workdir))
    const edges: FixtureEdge[] = []
    const matchKeys = new Set<string>()
    const commands: ReplayFixture['manifest']['commands'] = []
    let lastEdgeTarget = startNodeId

    for (const step of recipe.steps) {
      if (step.kind === 'mutate') {
        applyMutation(workdir, step.files)
        continue
      }
      const preNodeId = ensureNode(snapshot(workdir))
      const fixedNow = step.fixedNow ?? recipe.defaultFixedNow
      const output = runCli(binary, cliArgs(step), workdir, {...env, NAPL_FIXED_NOW: fixedNow})
      const postNodeId = ensureNode(snapshot(workdir))
      const args = argsFor(step)
      const canonicalArgs = canonicalizeArgs(args)
      const matchKey = `${step.commandId} ${canonicalArgs} ${preNodeId}`
      if (matchKeys.has(matchKey)) {
        throw new Error(`recipe produced a duplicate matching tuple: ${matchKey}`)
      }
      matchKeys.add(matchKey)
      const edge: FixtureEdge = {
        edgeId: edgeIdFor(step.commandId, canonicalArgs, preNodeId),
        commandId: step.commandId,
        canonicalArgs,
        args,
        sourceNodeId: lastEdgeTarget,
        preCommandNodeId: preNodeId,
        targetNodeId: postNodeId,
        result: buildResult({
          class: classify(output.exitCode, preNodeId, postNodeId),
          exitCode: output.exitCode,
          stdout: normalizeStream(output.stdout, workdir),
          stderr: normalizeStream(output.stderr, workdir),
        }),
        fixedNow,
      }
      if (step.actionId !== undefined) edge.actionId = step.actionId
      edges.push(edge)
      commands.push({commandId: step.commandId, args, fixedNow})
      lastEdgeTarget = postNodeId
    }

    const fixture: ReplayFixture = {
      fixtureFormatVersion: FIXTURE_FORMAT_VERSION,
      normalizationVersion: NORMALIZATION_VERSION,
      normalizationExclusions: [...DEFAULT_NORMALIZATION_EXCLUSIONS],
      toolchainContractVersion: recipe.toolchainContractVersion,
      backend: {name: 'fake-claude', digest: backendDigest},
      model: recipe.model,
      manifest: {
        recipeId: recipe.recipeId,
        binaryDigest,
        recordedAt: recipe.defaultFixedNow,
        commands,
      },
      startNodeId,
      nodes: [...nodes.values()],
      edges,
      attributions: recipe.attributions ?? [],
    }

    const validation = validateFixture(fixture)
    if (!validation.valid) {
      const detail = validation.issues.map((issue) => `${issue.where}: ${issue.message}`).join('\n')
      throw new Error(`recorded fixture failed validation, nothing written:\n${detail}`)
    }
    return fixture
  } finally {
    rmSync(workdir, {recursive: true, force: true})
    rmSync(harness, {recursive: true, force: true})
  }
}

export const writeFixture = (recipe: Recipe, fixture: ReplayFixture): string => {
  const outDir = join(repoRoot, 'apps/site/content/tutorial', recipe.lessonId, 'replay')
  mkdirSync(outDir, {recursive: true})
  const outPath = join(outDir, 'fixture.json')
  writeFileSync(outPath, `${JSON.stringify(fixture, null, 2)}\n`)
  return outPath
}
