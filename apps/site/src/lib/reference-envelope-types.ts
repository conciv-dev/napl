import type {DocsEnvelope} from '@napl-lang/sdk'

export type ReferenceFile = {
  readonly path: string
  readonly claim: 'whole' | 'range'
  readonly lines: readonly [number, number] | null
  readonly excerpt: string
}

export type ReferenceFenceSource = {
  readonly lines: readonly [number, number] | null
  readonly note: string
  readonly referenceStatus: 'fresh' | 'stale'
  readonly files: readonly ReferenceFile[]
}

export type ReferenceFence = {
  readonly id: string
  readonly lines: readonly [number, number] | null
  readonly markdown: string
  readonly sources: readonly ReferenceFenceSource[]
}

export type ReferenceSection = {
  readonly id: string
  readonly lines: readonly [number, number]
  readonly markdown: string
  readonly files: readonly ReferenceFile[]
  readonly fences: readonly ReferenceFence[]
  readonly referenceStatus: 'fresh' | 'stale'
}

export type ReferenceModule = {
  readonly name: string
  readonly title: string
  readonly description: string
  readonly markdown: string
  readonly promptPath: string
  readonly sections: readonly ReferenceSection[]
}

function asRecord(value: unknown): Record<string, unknown> {
  return typeof value === 'object' && value !== null ? (value as Record<string, unknown>) : {}
}

function asString(value: unknown): string {
  return typeof value === 'string' ? value : ''
}

function asArray(value: unknown): readonly unknown[] {
  return Array.isArray(value) ? value : []
}

function asReferenceStatus(value: unknown): 'fresh' | 'stale' {
  return value === 'stale' ? 'stale' : 'fresh'
}

function asLines(value: unknown): readonly [number, number] | null {
  const entries = asArray(value)
  const [start, end] = entries
  if (entries.length !== 2) return null
  return typeof start === 'number' && typeof end === 'number' ? [start, end] : null
}

function parseFile(value: unknown): ReferenceFile {
  const fields = asRecord(value)
  const claim = fields.claim === 'whole' ? 'whole' : 'range'
  return {
    path: asString(fields.path),
    claim,
    lines: asLines(fields.lines),
    excerpt: asString(fields.excerpt),
  }
}

function parseFenceSource(value: unknown): ReferenceFenceSource {
  const fields = asRecord(value)
  return {
    lines: asLines(fields.lines),
    note: asString(fields.note),
    referenceStatus: asReferenceStatus(fields.referenceStatus),
    files: asArray(fields.files).map(parseFile),
  }
}

function referenceFenceId(sectionId: string, index: number): string {
  return `${sectionId}-f${String(index)}`
}

function parseFence(sectionId: string, value: unknown, index: number): ReferenceFence {
  const fields = asRecord(value)
  return {
    id: referenceFenceId(sectionId, index),
    lines: asLines(fields.lines),
    markdown: asString(fields.markdown),
    sources: asArray(fields.sources).map(parseFenceSource),
  }
}

function parseSection(value: unknown): ReferenceSection {
  const fields = asRecord(value)
  const id = asString(fields.id)
  return {
    id,
    lines: asLines(fields.lines) ?? [0, 0],
    markdown: asString(fields.markdown),
    files: asArray(fields.files).map(parseFile),
    fences: asArray(fields.fences).map((fence, index) => parseFence(id, fence, index)),
    referenceStatus: asReferenceStatus(fields.referenceStatus),
  }
}

function parseModule(value: unknown): ReferenceModule {
  const fields = asRecord(value)
  return {
    name: asString(fields.name),
    title: asString(fields.title),
    description: asString(fields.description),
    markdown: asString(fields.markdown),
    promptPath: asString(fields.promptPath),
    sections: asArray(fields.sections).map(parseSection),
  }
}

export function parseReferenceModules(envelope: DocsEnvelope): ReferenceModule[] {
  return envelope.modules.map(parseModule).filter((module) => module.name.length > 0)
}

export function referenceModuleTitle(module: ReferenceModule): string {
  return module.title.length > 0 ? module.title : module.name
}
