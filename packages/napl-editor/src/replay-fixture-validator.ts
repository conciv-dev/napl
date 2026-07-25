import {
  canonicalizeArgs,
  DEFAULT_NORMALIZATION_EXCLUSIONS,
  edgeIdFor,
  FIXTURE_FORMAT_VERSION,
  hashTree,
  isWorkflowActionId,
  NORMALIZATION_VERSION,
  REPLAY_COMMAND_IDS,
  resultHashFor,
  type FixtureEdge,
  type FixtureNode,
  type ReplayCommandId,
  type ReplayFixture,
  type ResultClass,
} from './replay-fixture.ts'

export interface FixtureIssue {
  code: string
  message: string
  where: string
}

export interface FixtureValidation {
  valid: boolean
  issues: FixtureIssue[]
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value)

const RESULT_CLASSES: readonly ResultClass[] = ['ok', 'noop', 'error']

const isCommandId = (value: unknown): value is ReplayCommandId =>
  typeof value === 'string' && (REPLAY_COMMAND_IDS as readonly string[]).includes(value)

const structuralNode = (value: unknown, index: number, issues: FixtureIssue[]): value is FixtureNode => {
  const where = `nodes[${index}]`
  if (!isRecord(value)) {
    issues.push({code: 'node-shape', message: 'node is not an object', where})
    return false
  }
  if (typeof value.nodeId !== 'string') {
    issues.push({code: 'node-shape', message: 'nodeId must be a string', where})
    return false
  }
  if (!isRecord(value.tree)) {
    issues.push({code: 'node-shape', message: 'tree must be an object', where})
    return false
  }
  for (const [path, file] of Object.entries(value.tree)) {
    if (!isRecord(file) || (file.mode !== 'file' && file.mode !== 'exec') || typeof file.content !== 'string') {
      issues.push({code: 'node-shape', message: `tree entry ${path} is malformed`, where})
      return false
    }
  }
  return true
}

const structuralEdge = (value: unknown, index: number, issues: FixtureIssue[]): value is FixtureEdge => {
  const where = `edges[${index}]`
  if (!isRecord(value)) {
    issues.push({code: 'edge-shape', message: 'edge is not an object', where})
    return false
  }
  const stringFields = ['edgeId', 'canonicalArgs', 'sourceNodeId', 'preCommandNodeId', 'targetNodeId', 'fixedNow']
  for (const field of stringFields) {
    if (typeof value[field] !== 'string') {
      issues.push({code: 'edge-shape', message: `${field} must be a string`, where})
      return false
    }
  }
  if (!isCommandId(value.commandId)) {
    issues.push({code: 'edge-shape', message: 'commandId is not a known command', where})
    return false
  }
  if (!isRecord(value.args) || typeof value.args.target !== 'string') {
    issues.push({code: 'edge-shape', message: 'args.target must be a string', where})
    return false
  }
  const result = value.result
  if (
    !isRecord(result) ||
    typeof result.resultHash !== 'string' ||
    typeof result.exitCode !== 'number' ||
    typeof result.stdout !== 'string' ||
    typeof result.stderr !== 'string' ||
    !(RESULT_CLASSES as readonly unknown[]).includes(result.class)
  ) {
    issues.push({code: 'edge-shape', message: 'result is malformed', where})
    return false
  }
  if (value.actionId !== undefined && !isWorkflowActionId(value.actionId)) {
    issues.push({
      code: 'action-id',
      message: `actionId ${String(value.actionId)} is not a known workflow action`,
      where,
    })
    return false
  }
  return true
}

const validateStructure = (fixture: ReplayFixture, issues: FixtureIssue[]): boolean => {
  let ok = true
  if (fixture.fixtureFormatVersion !== FIXTURE_FORMAT_VERSION) {
    issues.push({
      code: 'format-version',
      message: `unsupported fixtureFormatVersion ${fixture.fixtureFormatVersion}, expected ${FIXTURE_FORMAT_VERSION}`,
      where: 'fixture',
    })
    ok = false
  }
  if (fixture.normalizationVersion !== NORMALIZATION_VERSION) {
    issues.push({
      code: 'normalization-version',
      message: `unsupported normalizationVersion ${fixture.normalizationVersion}, expected ${NORMALIZATION_VERSION}`,
      where: 'fixture',
    })
    ok = false
  }
  if (typeof fixture.toolchainContractVersion !== 'string' || fixture.toolchainContractVersion === '') {
    issues.push({code: 'contract-version', message: 'toolchainContractVersion is required', where: 'fixture'})
    ok = false
  }
  if (typeof fixture.backend?.name !== 'string' || typeof fixture.backend?.digest !== 'string') {
    issues.push({code: 'backend-identity', message: 'backend identity is required', where: 'fixture'})
    ok = false
  }
  if (typeof fixture.model?.name !== 'string') {
    issues.push({code: 'model-identity', message: 'model identity is required', where: 'fixture'})
    ok = false
  }
  if (typeof fixture.manifest?.binaryDigest !== 'string' || typeof fixture.manifest?.recipeId !== 'string') {
    issues.push({code: 'manifest', message: 'recording manifest is incomplete', where: 'fixture'})
    ok = false
  }
  if (typeof fixture.startNodeId !== 'string') {
    issues.push({code: 'start-node', message: 'startNodeId must be a string', where: 'fixture'})
    ok = false
  }
  if (
    !Array.isArray(fixture.normalizationExclusions) ||
    !fixture.normalizationExclusions.every((e) => typeof e === 'string')
  ) {
    issues.push({
      code: 'normalization-exclusions',
      message: 'normalizationExclusions must be a recorded list of strings',
      where: 'fixture',
    })
    ok = false
  } else if (
    fixture.normalizationVersion === NORMALIZATION_VERSION &&
    (fixture.normalizationExclusions.length !== DEFAULT_NORMALIZATION_EXCLUSIONS.length ||
      !fixture.normalizationExclusions.every((entry, index) => entry === DEFAULT_NORMALIZATION_EXCLUSIONS[index]))
  ) {
    issues.push({
      code: 'normalization-exclusions',
      message: `recorded normalizationExclusions [${fixture.normalizationExclusions.join(', ')}] do not match normalizationVersion ${NORMALIZATION_VERSION} policy [${DEFAULT_NORMALIZATION_EXCLUSIONS.join(', ')}]`,
      where: 'fixture',
    })
    ok = false
  }
  if (!Array.isArray(fixture.nodes) || !Array.isArray(fixture.edges) || !Array.isArray(fixture.attributions)) {
    issues.push({code: 'collections', message: 'nodes, edges, and attributions must be arrays', where: 'fixture'})
    return false
  }
  fixture.nodes.forEach((node, index) => {
    if (!structuralNode(node, index, issues)) ok = false
  })
  fixture.edges.forEach((edge, index) => {
    if (!structuralEdge(edge, index, issues)) ok = false
  })
  return ok
}

const expectContractVersion = (fixture: ReplayFixture, required: string | undefined, issues: FixtureIssue[]): void => {
  if (required === undefined) return
  if (fixture.toolchainContractVersion !== required) {
    issues.push({
      code: 'contract-gate',
      message: `fixture pins toolchainContractVersion ${fixture.toolchainContractVersion}, pipeline requires ${required}; re-record`,
      where: 'fixture',
    })
  }
}

export interface ValidateOptions {
  requiredContractVersion?: string
}

export const validateFixture = (fixture: ReplayFixture, options: ValidateOptions = {}): FixtureValidation => {
  const issues: FixtureIssue[] = []
  if (!validateStructure(fixture, issues)) return {valid: false, issues}

  expectContractVersion(fixture, options.requiredContractVersion, issues)

  const nodeIds = new Set<string>()
  fixture.nodes.forEach((node, index) => {
    if (nodeIds.has(node.nodeId)) {
      issues.push({code: 'node-duplicate', message: `duplicate nodeId ${node.nodeId}`, where: `nodes[${index}]`})
    }
    nodeIds.add(node.nodeId)
    const recomputed = hashTree(node.tree)
    if (recomputed !== node.nodeId) {
      issues.push({
        code: 'node-address',
        message: `nodeId ${node.nodeId} does not match content address ${recomputed}`,
        where: `nodes[${index}]`,
      })
    }
  })

  if (!nodeIds.has(fixture.startNodeId)) {
    issues.push({
      code: 'start-node-missing',
      message: `startNodeId ${fixture.startNodeId} is not a node`,
      where: 'fixture',
    })
  }

  const edgeIds = new Set<string>()
  const matchKeys = new Set<string>()
  const targetNodeIds = new Set<string>(fixture.edges.map((edge) => edge.targetNodeId))
  fixture.edges.forEach((edge, index) => {
    const where = `edges[${index}]`
    for (const [label, id] of [
      ['sourceNodeId', edge.sourceNodeId],
      ['preCommandNodeId', edge.preCommandNodeId],
      ['targetNodeId', edge.targetNodeId],
    ] as const) {
      if (!nodeIds.has(id)) {
        issues.push({code: 'edge-dangling', message: `${label} ${id} resolves to no node`, where})
      }
    }

    const canonical = canonicalizeArgs(edge.args)
    if (canonical !== edge.canonicalArgs) {
      issues.push({
        code: 'canonical-args',
        message: `canonicalArgs "${edge.canonicalArgs}" does not match derived "${canonical}"`,
        where,
      })
    }

    const derivedId = edgeIdFor(edge.commandId, edge.canonicalArgs, edge.preCommandNodeId)
    if (derivedId !== edge.edgeId) {
      issues.push({
        code: 'edge-id',
        message: `edgeId ${edge.edgeId} does not match derivation ${derivedId}`,
        where,
      })
    }
    if (edgeIds.has(edge.edgeId)) {
      issues.push({code: 'edge-duplicate', message: `duplicate edgeId ${edge.edgeId}`, where})
    }
    edgeIds.add(edge.edgeId)

    const matchKey = `${edge.commandId} ${edge.canonicalArgs} ${edge.preCommandNodeId}`
    if (matchKeys.has(matchKey)) {
      issues.push({
        code: 'match-collision',
        message: `two edges share matching tuple ${matchKey}`,
        where,
      })
    }
    matchKeys.add(matchKey)

    const recomputedResult = resultHashFor({
      class: edge.result.class,
      exitCode: edge.result.exitCode,
      stdout: edge.result.stdout,
      stderr: edge.result.stderr,
    })
    if (recomputedResult !== edge.result.resultHash) {
      issues.push({
        code: 'result-hash',
        message: `result hash ${edge.result.resultHash} does not match content ${recomputedResult}`,
        where,
      })
    }

    if (edge.result.class === 'error' && edge.targetNodeId !== edge.preCommandNodeId) {
      issues.push({
        code: 'error-edge',
        message: 'error-classed edge must target its preCommandNodeId',
        where,
      })
    }
    if (edge.commandId === 'gen-force' && edge.args.module === undefined && edge.canonicalArgs.includes('module=')) {
      issues.push({code: 'args-consistency', message: 'canonicalArgs mentions a module not present in args', where})
    }
    if (edge.sourceNodeId !== fixture.startNodeId && !targetNodeIds.has(edge.sourceNodeId)) {
      issues.push({
        code: 'edge-source',
        message: `sourceNodeId ${edge.sourceNodeId} is neither the start node nor the target of any recorded edge; a recorded history can only reach the start node or a played edge's target`,
        where,
      })
    }
  })

  validateAttributions(fixture, nodeIds, issues)

  return {valid: issues.length === 0, issues}
}

const validateAttributions = (fixture: ReplayFixture, nodeIds: Set<string>, issues: FixtureIssue[]): void => {
  fixture.attributions.forEach((record, index) => {
    const where = `attributions[${index}]`
    if (
      typeof record.genId !== 'string' ||
      typeof record.generatedRangeId !== 'string' ||
      typeof record.promptSentenceId !== 'string' ||
      typeof record.nodeId !== 'string'
    ) {
      issues.push({code: 'attribution-shape', message: 'attribution record is malformed', where})
      return
    }
    if (!nodeIds.has(record.nodeId)) {
      issues.push({
        code: 'attribution-dangling',
        message: `attribution nodeId ${record.nodeId} resolves to no node`,
        where,
      })
    }
  })
}
