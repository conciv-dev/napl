import {pageSchema} from 'fumadocs-core/source/schema'
import {tutorialCheckSchema} from '@napl-lang/editor/replay'
import {z} from 'zod'

export const lessonEngineSchema = z.enum(['none', 'replay', 'live'])

export const lessonFileSchema = z.object({
  name: z.string(),
  language: z.enum(['napl', 'source', 'mapl']),
})

export const lessonFrontmatterFields = {
  id: z.string().regex(/^[a-z0-9-]+$/),
  part: z.number().int().positive(),
  partTitle: z.string(),
  order: z.number().int().positive(),
  objective: z.string(),
  engine: lessonEngineSchema,
  files: z.array(lessonFileSchema).min(1),
  checks: z.array(tutorialCheckSchema),
  notes: z.string().optional(),
}

export const lessonFrontmatterSchema = pageSchema.extend(lessonFrontmatterFields)

export type LessonFrontmatter = z.infer<typeof lessonFrontmatterSchema>

export const tutorialFixtureFileSchema = lessonFileSchema.extend({
  content: z.string(),
})

const replayCommandIdSchema = z.enum(['gen', 'gen-force', 'reconcile'])
const workflowActionIdSchema = z.enum(['reconcile-amend', 'drift-discard'])
const resultClassSchema = z.enum(['ok', 'noop', 'error'])
const fileModeSchema = z.enum(['file', 'exec'])

const normalizedFileSchema = z.strictObject({
  mode: fileModeSchema,
  content: z.string(),
})

const normalizedTreeSchema = z.record(z.string(), normalizedFileSchema)

const commandArgsSchema = z.strictObject({
  target: z.string(),
  module: z.string().optional(),
})

const edgeResultSchema = z.strictObject({
  resultHash: z.string(),
  class: resultClassSchema,
  exitCode: z.number(),
  stdout: z.string(),
  stderr: z.string(),
})

const fixtureNodeSchema = z.strictObject({
  nodeId: z.string(),
  tree: normalizedTreeSchema,
})

const fixtureEdgeSchema = z.strictObject({
  edgeId: z.string(),
  commandId: replayCommandIdSchema,
  canonicalArgs: z.string(),
  args: commandArgsSchema,
  sourceNodeId: z.string(),
  preCommandNodeId: z.string(),
  targetNodeId: z.string(),
  result: edgeResultSchema,
  fixedNow: z.string(),
  actionId: workflowActionIdSchema.optional(),
})

const recordedCommandSchema = z.strictObject({
  commandId: replayCommandIdSchema,
  args: commandArgsSchema,
  fixedNow: z.string(),
})

const recordingManifestSchema = z.strictObject({
  recipeId: z.string(),
  binaryDigest: z.string(),
  recordedAt: z.string(),
  commands: z.array(recordedCommandSchema),
})

const attributionRecordSchema = z.strictObject({
  genId: z.string(),
  generatedRangeId: z.string(),
  promptSentenceId: z.string(),
  nodeId: z.string(),
})

export const replayFixtureSchema = z.strictObject({
  fixtureFormatVersion: z.number(),
  normalizationVersion: z.number(),
  normalizationExclusions: z.array(z.string()),
  toolchainContractVersion: z.string(),
  backend: z.strictObject({name: z.string(), digest: z.string()}),
  model: z.strictObject({name: z.string()}),
  manifest: recordingManifestSchema,
  startNodeId: z.string(),
  nodes: z.array(fixtureNodeSchema),
  edges: z.array(fixtureEdgeSchema),
  attributions: z.array(attributionRecordSchema),
})

export const tutorialFixturePayloadSchema = z.strictObject({
  files: z.array(tutorialFixtureFileSchema),
  checks: z.array(tutorialCheckSchema),
  solution: z.record(z.string(), z.string()),
  replay: z.strictObject({fixture: replayFixtureSchema}).nullable(),
})

export type TutorialFixturePayload = z.infer<typeof tutorialFixturePayloadSchema>

export const tutorialRouteMetadataSchema = z.object({
  id: z.string(),
  part: z.number().int().positive(),
  partTitle: z.string(),
  order: z.number().int().positive(),
  title: z.string(),
  objective: z.string(),
  engine: lessonEngineSchema,
  completeOnVisit: z.boolean(),
})

export type TutorialRouteMetadata = z.infer<typeof tutorialRouteMetadataSchema>
