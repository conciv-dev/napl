import {
  buildResult,
  canonicalizeArgs,
  DEFAULT_NORMALIZATION_EXCLUSIONS,
  edgeIdFor,
  FIXTURE_FORMAT_VERSION,
  nodeIdFor,
  normalizeTree,
  NORMALIZATION_VERSION,
  type AttributionRecord,
  type CommandArgs,
  type FixtureEdge,
  type FixtureNode,
  type RawTree,
  type ReplayCommandId,
  type ReplayFixture,
  type ResultClass,
  type TutorialCheck,
  type WorkflowActionId,
} from '@napl-lang/editor/replay'
import {REQUIRED_CONTRACT_VERSION} from './replay-contract.ts'

const PROMPT_START = '---\nmodule: greeting\ntargets: [typescript]\n---\n# Greeting\n\nSay hi.\n'
const PROMPT_FIXED = '---\nmodule: greeting\ntargets: [typescript]\n---\n# Greeting\n\nReturn Hello, <name>!\n'
const PROMPT_FIXED_ALT =
  '---\nmodule: greeting\ntargets: [typescript]\n---\n# Greeting\n\nGreet a person as Hello, <name>!\n'
const OUT_FLAGGED = 'export const greet = () => "hi"\n'
const OUT_CLEAN = 'export const greet = (name: string) => `Hello, ${name}!`\n'

export const trees = {
  start: {'greeting.napl': PROMPT_START},
  flagged: {'greeting.napl': PROMPT_START, 'src/greeting.ts': OUT_FLAGGED},
  fixed: {'greeting.napl': PROMPT_FIXED, 'src/greeting.ts': OUT_FLAGGED},
  fixedAlt: {'greeting.napl': PROMPT_FIXED_ALT, 'src/greeting.ts': OUT_FLAGGED},
  clean: {'greeting.napl': PROMPT_FIXED, 'src/greeting.ts': OUT_CLEAN},
  fixedDirect: {'greeting.napl': PROMPT_FIXED},
  broken: {'greeting.napl': 'no frontmatter at all\n'},
  drift: {'greeting.napl': PROMPT_FIXED, 'src/greeting.ts': `${OUT_CLEAN}// hand edit\n`},
  reconciled: {
    'greeting.napl': `${PROMPT_FIXED}\nUppercase the name.\n`,
    'src/greeting.ts': `${OUT_CLEAN}// hand edit\n`,
  },
} satisfies Record<string, RawTree>

export type TreeKey = keyof typeof trees

export const nid = (key: TreeKey): string => nodeIdFor(trees[key])

const TS: CommandArgs = {target: 'typescript'}

interface EdgeSpec {
  commandId: ReplayCommandId
  args: CommandArgs
  source: TreeKey
  pre: TreeKey
  target: TreeKey
  cls: ResultClass
  stdout: string
  stderr: string
  actionId?: WorkflowActionId
}

export const edgeSpecs = {
  flagged: {
    commandId: 'gen',
    args: TS,
    source: 'start',
    pre: 'start',
    target: 'flagged',
    cls: 'ok',
    stdout: 'gen: flagged reply',
    stderr: '',
  },
  clean: {
    commandId: 'gen',
    args: TS,
    source: 'flagged',
    pre: 'fixed',
    target: 'clean',
    cls: 'ok',
    stdout: 'gen: clean reply',
    stderr: '',
  },
  cleanAlt: {
    commandId: 'gen',
    args: TS,
    source: 'flagged',
    pre: 'fixedAlt',
    target: 'clean',
    cls: 'ok',
    stdout: 'gen: clean reply',
    stderr: '',
  },
  cleanDirect: {
    commandId: 'gen',
    args: TS,
    source: 'start',
    pre: 'fixedDirect',
    target: 'clean',
    cls: 'ok',
    stdout: 'gen: clean reply',
    stderr: '',
  },
  err: {
    commandId: 'gen',
    args: TS,
    source: 'start',
    pre: 'broken',
    target: 'broken',
    cls: 'error',
    stdout: '',
    stderr: 'missing field module',
  },
  noop: {
    commandId: 'reconcile',
    args: TS,
    source: 'clean',
    pre: 'clean',
    target: 'clean',
    cls: 'noop',
    stdout: 'nothing to reconcile',
    stderr: '',
  },
  reconcile: {
    commandId: 'reconcile',
    args: TS,
    source: 'clean',
    pre: 'drift',
    target: 'reconciled',
    cls: 'ok',
    stdout: 'folded drift into the prompt',
    stderr: '',
    actionId: 'reconcile-amend',
  },
  discard: {
    commandId: 'gen-force',
    args: TS,
    source: 'clean',
    pre: 'drift',
    target: 'clean',
    cls: 'ok',
    stdout: 'regenerated',
    stderr: '',
    actionId: 'drift-discard',
  },
} satisfies Record<string, EdgeSpec>

export type EdgeKey = keyof typeof edgeSpecs

export const eid = (key: EdgeKey): string => {
  const spec = edgeSpecs[key]
  return edgeIdFor(spec.commandId, canonicalizeArgs(spec.args), nid(spec.pre))
}

const mkNode = (raw: RawTree): FixtureNode => ({nodeId: nodeIdFor(raw), tree: normalizeTree(raw)})

const mkEdge = (spec: EdgeSpec): FixtureEdge => {
  const preCommandNodeId = nid(spec.pre)
  const canonicalArgs = canonicalizeArgs(spec.args)
  const edge: FixtureEdge = {
    edgeId: edgeIdFor(spec.commandId, canonicalArgs, preCommandNodeId),
    commandId: spec.commandId,
    canonicalArgs,
    args: spec.args,
    sourceNodeId: nid(spec.source),
    preCommandNodeId,
    targetNodeId: nid(spec.target),
    result: buildResult({
      class: spec.cls,
      exitCode: spec.cls === 'error' ? 1 : 0,
      stdout: spec.stdout,
      stderr: spec.stderr,
    }),
    fixedNow: '2026-07-25T00:00:00.000Z',
  }
  if (spec.actionId !== undefined) edge.actionId = spec.actionId
  return edge
}

export const attributions: AttributionRecord[] = [
  {genId: 'gen-1', generatedRangeId: 'range-1', promptSentenceId: 'sentence-1', nodeId: nid('flagged')},
  {genId: 'gen-1', generatedRangeId: 'range-3', promptSentenceId: 'sentence-2', nodeId: nid('clean')},
]

export const buildReplayGraph = (): ReplayFixture => {
  const nodeByKey = new Map<string, FixtureNode>()
  for (const raw of Object.values(trees)) {
    const node = mkNode(raw)
    nodeByKey.set(node.nodeId, node)
  }
  const edges = Object.values(edgeSpecs).map(mkEdge)
  return {
    fixtureFormatVersion: FIXTURE_FORMAT_VERSION,
    normalizationVersion: NORMALIZATION_VERSION,
    normalizationExclusions: [...DEFAULT_NORMALIZATION_EXCLUSIONS],
    toolchainContractVersion: REQUIRED_CONTRACT_VERSION,
    backend: {name: 'fake-claude', digest: 'sha256:synthetic-backend'},
    model: {name: 'synthetic'},
    manifest: {
      recipeId: 'synthetic-preview',
      binaryDigest: 'sha256:synthetic-binary',
      recordedAt: '2026-07-25T00:00:00.000Z',
      commands: Object.values(edgeSpecs).map((spec) => ({
        commandId: spec.commandId,
        args: spec.args,
        fixedNow: '2026-07-25T00:00:00.000Z',
      })),
    },
    startNodeId: nid('start'),
    nodes: [...nodeByKey.values()],
    edges,
    attributions,
  }
}

export const previewChecks = (): TutorialCheck[] => [
  {
    kind: 'replay-sequence',
    id: 'flagged-then-clean',
    label: 'Run the flagged gen, fix the prompt, then run the clean gen',
    steps: [[eid('flagged')], [eid('clean')]],
  },
  {
    kind: 'replay-node',
    id: 'reach-clean',
    label: 'Reach the clean generated state',
    nodeId: nid('clean'),
  },
]
