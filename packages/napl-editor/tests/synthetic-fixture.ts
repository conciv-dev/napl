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
  type WorkflowActionId,
} from '../src/index.ts'

export const PROMPT_START = '---\nmodule: greeting\ntargets: [typescript]\n---\n# Greeting\n\nSay hi.\n'
export const PROMPT_FIXED = '---\nmodule: greeting\ntargets: [typescript]\n---\n# Greeting\n\nReturn Hello, <name>!\n'
export const PROMPT_FIXED_ALT =
  '---\nmodule: greeting\ntargets: [typescript]\n---\n# Greeting\n\nGreet a person as Hello, <name>!\n'
const OUT_FLAGGED = 'export const greet = () => "hi"\n'
const OUT_CLEAN = 'export const greet = (name: string) => `Hello, ${name}!`\n'

export const trees: Record<string, RawTree> = {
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
}

export const nid = (key: keyof typeof trees): string => nodeIdFor(trees[key] as RawTree)

const mkNode = (raw: RawTree): FixtureNode => ({nodeId: nodeIdFor(raw), tree: normalizeTree(raw)})

interface EdgeSpec {
  commandId: ReplayCommandId
  args: CommandArgs
  source: keyof typeof trees
  pre: keyof typeof trees
  target: keyof typeof trees
  cls: ResultClass
  stdout: string
  actionId?: WorkflowActionId
}

const mkEdge = (spec: EdgeSpec): FixtureEdge => {
  const preCommandNodeId = nid(spec.pre)
  const targetNodeId = nid(spec.target)
  const canonicalArgs = canonicalizeArgs(spec.args)
  const edge: FixtureEdge = {
    edgeId: edgeIdFor(spec.commandId, canonicalArgs, preCommandNodeId),
    commandId: spec.commandId,
    canonicalArgs,
    args: spec.args,
    sourceNodeId: nid(spec.source),
    preCommandNodeId,
    targetNodeId,
    result: buildResult({
      class: spec.cls,
      exitCode: spec.cls === 'error' ? 1 : 0,
      stdout: spec.stdout,
      stderr: '',
    }),
    fixedNow: '2026-07-25T00:00:00.000Z',
  }
  if (spec.actionId !== undefined) edge.actionId = spec.actionId
  return edge
}

const TS: CommandArgs = {target: 'typescript'}

export const edgeSpecs = {
  flagged: {
    commandId: 'gen',
    args: TS,
    source: 'start',
    pre: 'start',
    target: 'flagged',
    cls: 'ok',
    stdout: 'gen: flagged reply',
  },
  clean: {
    commandId: 'gen',
    args: TS,
    source: 'flagged',
    pre: 'fixed',
    target: 'clean',
    cls: 'ok',
    stdout: 'gen: clean reply',
  },
  cleanAlt: {
    commandId: 'gen',
    args: TS,
    source: 'flagged',
    pre: 'fixedAlt',
    target: 'clean',
    cls: 'ok',
    stdout: 'gen: clean reply',
  },
  cleanDirect: {
    commandId: 'gen',
    args: TS,
    source: 'start',
    pre: 'fixedDirect',
    target: 'clean',
    cls: 'ok',
    stdout: 'gen: clean reply',
  },
  err: {
    commandId: 'gen',
    args: TS,
    source: 'start',
    pre: 'broken',
    target: 'broken',
    cls: 'error',
    stdout: 'missing field module',
  },
  noop: {
    commandId: 'reconcile',
    args: TS,
    source: 'clean',
    pre: 'clean',
    target: 'clean',
    cls: 'noop',
    stdout: 'nothing to reconcile',
  },
  reconcile: {
    commandId: 'reconcile',
    args: TS,
    source: 'clean',
    pre: 'drift',
    target: 'reconciled',
    cls: 'ok',
    stdout: 'folded drift',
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
    actionId: 'drift-discard',
  },
} satisfies Record<string, EdgeSpec>

export const edgeId = (key: keyof typeof edgeSpecs): string => mkEdge(edgeSpecs[key]).edgeId

export const attributions: AttributionRecord[] = [
  {
    genId: 'gen-1',
    generatedRangeId: 'range-1',
    promptSentenceId: 'sentence-1',
    nodeId: nodeIdFor(trees.flagged as RawTree),
  },
  {
    genId: 'gen-1',
    generatedRangeId: 'range-3',
    promptSentenceId: 'sentence-2',
    nodeId: nodeIdFor(trees.clean as RawTree),
  },
]

export const buildSyntheticFixture = (): ReplayFixture => {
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
    toolchainContractVersion: 'test-contract-1',
    backend: {name: 'fake-claude', digest: 'sha256:test'},
    model: {name: 'fake'},
    manifest: {
      recipeId: 'synthetic',
      binaryDigest: 'sha256:test-binary',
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
