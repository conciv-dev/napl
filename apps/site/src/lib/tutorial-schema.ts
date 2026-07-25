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

export const tutorialFixturePayloadSchema = z.strictObject({
  files: z.array(tutorialFixtureFileSchema),
  checks: z.array(tutorialCheckSchema),
  solution: z.record(z.string(), z.string()),
  replay: z.object({fixture: z.unknown()}).nullable(),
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
