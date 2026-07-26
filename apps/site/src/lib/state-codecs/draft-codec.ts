import {compressToEncodedURIComponent, decompressFromEncodedURIComponent} from 'lz-string'
import {z} from 'zod'

export const DRAFT_VERSION = 1
export const DRAFT_FRAGMENT_PREFIX = 'draft/'
export const MAX_COMPRESSED_LENGTH = 8192
export const MAX_DECOMPRESSED_LENGTH = 262144

const FORBIDDEN_FILE_KEYS: readonly string[] = ['__proto__', 'prototype', 'constructor']

const playedEntrySchema = z.strictObject({
  edgeId: z.string(),
  commandId: z.string(),
  targetNodeId: z.string(),
  actionId: z.string().optional(),
})

const draftEnvelopeSchema = z.strictObject({
  v: z.literal(DRAFT_VERSION),
  lesson: z.string(),
  files: z.record(z.string(), z.string()),
  activeFile: z.string().optional(),
  replay: z.strictObject({played: z.array(playedEntrySchema)}).optional(),
})

export type PlayedEntry = z.infer<typeof playedEntrySchema>
export type DraftEnvelope = z.infer<typeof draftEnvelopeSchema>

export interface DecodeDraftOptions {
  readonly lesson: string
  readonly files?: readonly string[]
}

const serialize = (envelope: DraftEnvelope): string => {
  const out: Record<string, unknown> = {v: envelope.v, lesson: envelope.lesson, files: envelope.files}
  if (envelope.activeFile !== undefined) out.activeFile = envelope.activeFile
  if (envelope.replay !== undefined) {
    out.replay = {
      played: envelope.replay.played.map((entry) => {
        const record: Record<string, unknown> = {
          edgeId: entry.edgeId,
          commandId: entry.commandId,
          targetNodeId: entry.targetNodeId,
        }
        if (entry.actionId !== undefined) record.actionId = entry.actionId
        return record
      }),
    }
  }
  return JSON.stringify(out)
}

const safeFiles = (
  files: Readonly<Record<string, string>>,
  allowed: ReadonlySet<string> | null,
): Record<string, string> | null => {
  const out: Record<string, string> = Object.create(null)
  for (const [name, content] of Object.entries(files)) {
    if (FORBIDDEN_FILE_KEYS.includes(name)) return null
    if (allowed !== null && !allowed.has(name)) return null
    out[name] = content
  }
  return out
}

export function encodeDraft(envelope: DraftEnvelope): string {
  return compressToEncodedURIComponent(serialize(envelope))
}

export function decodeDraft(compressed: string, options: DecodeDraftOptions): DraftEnvelope | null {
  if (compressed.length === 0) return null
  if (compressed.length > MAX_COMPRESSED_LENGTH) return null
  const raw = decompressFromEncodedURIComponent(compressed) as string | null
  if (raw === null || raw.length === 0) return null
  if (raw.length > MAX_DECOMPRESSED_LENGTH) return null
  let parsed: unknown
  try {
    parsed = JSON.parse(raw)
  } catch {
    return null
  }
  const result = draftEnvelopeSchema.safeParse(parsed)
  if (!result.success) return null
  const envelope = result.data
  if (envelope.lesson !== options.lesson) return null
  const allowed = options.files === undefined ? null : new Set(options.files)
  const files = safeFiles(envelope.files, allowed)
  if (files === null) return null
  if (envelope.activeFile !== undefined && !(envelope.activeFile in files)) return null
  return {...envelope, files}
}

export function encodeDraftFragment(envelope: DraftEnvelope): string {
  return DRAFT_FRAGMENT_PREFIX + encodeDraft(envelope)
}

export function parseDraftFragment(fragment: string, options: DecodeDraftOptions): DraftEnvelope | null {
  const withoutHash = fragment.startsWith('#') ? fragment.slice(1) : fragment
  if (!withoutHash.startsWith(DRAFT_FRAGMENT_PREFIX)) return null
  return decodeDraft(withoutHash.slice(DRAFT_FRAGMENT_PREFIX.length), options)
}
