import {
  applyPatch,
  canonicalizeArgs,
  divergingFiles,
  hashTree,
  matchKeyFor,
  nearestNode,
  nodeMap,
  normalizeTree,
  type CommandArgs,
  type EdgeResult,
  type FixtureEdge,
  type FixtureNode,
  type NormalizationExclusions,
  type NormalizedTree,
  type RawPatch,
  type RawTree,
  type ReplayCommandId,
  type ReplayFixture,
  type WorkflowActionId,
} from './replay-fixture.ts'

export interface PlayedEdge {
  edgeId: string
  commandId: ReplayCommandId
  targetNodeId: string
  actionId?: WorkflowActionId
}

export interface NoMatchNotice {
  nearestNodeId: string | null
  divergingFiles: string[]
}

export type CommandOutcome =
  | {matched: true; edge: FixtureEdge; result: EdgeResult; targetNodeId: string}
  | {matched: false; notice: NoMatchNotice}

export interface ReplayPlayerState {
  currentNodeId: string
  startNodeId: string
  played: PlayedEdge[]
  files: Record<string, string>
}

export interface ReplayPlayer {
  startNodeId: string
  currentNodeId(): string
  played(): PlayedEdge[]
  files(): Record<string, string>
  tree(): NormalizedTree
  mutate(patch: RawPatch): void
  runCommand(commandId: ReplayCommandId, args: CommandArgs): CommandOutcome
  reset(): void
  snapshot(): ReplayPlayerState
}

const treeToFiles = (tree: NormalizedTree): Record<string, string> => {
  const files: Record<string, string> = {}
  for (const [path, file] of Object.entries(tree)) files[path] = file.content
  return files
}

export const createReplayPlayer = (fixture: ReplayFixture): ReplayPlayer => {
  const nodes = nodeMap(fixture)
  const start = nodes.get(fixture.startNodeId)
  if (!start) throw new Error(`replay fixture start node ${fixture.startNodeId} is missing`)

  const exclusions: NormalizationExclusions = fixture.normalizationExclusions
  const edgeByKey = new Map<string, FixtureEdge>()
  for (const edge of fixture.edges) {
    edgeByKey.set(matchKeyFor(edge.commandId, edge.canonicalArgs, edge.preCommandNodeId), edge)
  }

  let workspace: NormalizedTree = {...start.tree}
  let currentNodeId = fixture.startNodeId
  let played: PlayedEdge[] = []

  const syncNode = (): void => {
    currentNodeId = hashTree(workspace)
  }

  const mutate = (patch: RawPatch): void => {
    workspace = applyPatch(workspace, patch, exclusions)
    syncNode()
  }

  const noMatch = (): CommandOutcome => {
    const candidates = fixture.nodes.filter((node): node is FixtureNode => node.nodeId !== currentNodeId)
    const nearest = nearestNode(workspace, candidates.length > 0 ? candidates : fixture.nodes)
    return {matched: false, notice: {nearestNodeId: nearest.nearestNodeId, divergingFiles: nearest.divergingFiles}}
  }

  const runCommand = (commandId: ReplayCommandId, args: CommandArgs): CommandOutcome => {
    const canonical = canonicalizeArgs(args)
    const edge = edgeByKey.get(matchKeyFor(commandId, canonical, currentNodeId))
    if (!edge) return noMatch()
    const target = nodes.get(edge.targetNodeId)
    if (!target) return noMatch()
    workspace = {...target.tree}
    currentNodeId = edge.targetNodeId
    const playedEdge: PlayedEdge = {edgeId: edge.edgeId, commandId: edge.commandId, targetNodeId: edge.targetNodeId}
    if (edge.actionId !== undefined) playedEdge.actionId = edge.actionId
    played = [...played, playedEdge]
    return {matched: true, edge, result: edge.result, targetNodeId: edge.targetNodeId}
  }

  const reset = (): void => {
    workspace = {...start.tree}
    currentNodeId = fixture.startNodeId
    played = []
  }

  return {
    startNodeId: fixture.startNodeId,
    currentNodeId: () => currentNodeId,
    played: () => played,
    files: () => treeToFiles(workspace),
    tree: () => workspace,
    mutate,
    runCommand,
    reset,
    snapshot: () => ({
      currentNodeId,
      startNodeId: fixture.startNodeId,
      played: [...played],
      files: treeToFiles(workspace),
    }),
  }
}

export const nodeDivergence = (
  fixture: ReplayFixture,
  files: RawTree,
): {nearestNodeId: string | null; divergingFiles: string[]} => {
  const tree = normalizeTree(files, fixture.normalizationExclusions)
  return nearestNode(tree, fixture.nodes)
}

export const filesDiverging = (fixture: ReplayFixture, nodeId: string, files: RawTree): string[] => {
  const tree = normalizeTree(files, fixture.normalizationExclusions)
  const node = nodeMap(fixture).get(nodeId)
  if (!node) return Object.keys(tree).toSorted()
  return divergingFiles(tree, node.tree)
}
