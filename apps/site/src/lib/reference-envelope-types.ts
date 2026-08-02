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

function asLines(value: unknown): readonly [number, number] | null {
  if (!Array.isArray(value) || value.length !== 2) return null
  const [start, end] = value as unknown[]
  if (typeof start !== 'number' || typeof end !== 'number') return null
  return [start, end]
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
    referenceStatus: fields.referenceStatus === 'stale' ? 'stale' : 'fresh',
    files: Array.isArray(fields.files) ? fields.files.map(parseFile) : [],
  }
}

export function referenceFenceId(sectionId: string, index: number): string {
  return `${sectionId}-f${String(index)}`
}

function parseFence(sectionId: string, value: unknown, index: number): ReferenceFence {
  const fields = asRecord(value)
  return {
    id: referenceFenceId(sectionId, index),
    lines: asLines(fields.lines),
    markdown: asString(fields.markdown),
    sources: Array.isArray(fields.sources) ? fields.sources.map(parseFenceSource) : [],
  }
}

function parseSection(value: unknown): ReferenceSection {
  const fields = asRecord(value)
  const lines = asLines(fields.lines) ?? [0, 0]
  const files = Array.isArray(fields.files) ? fields.files.map(parseFile) : []
  const id = asString(fields.id)
  const fences = Array.isArray(fields.fences) ? fields.fences.map((fence, index) => parseFence(id, fence, index)) : []
  return {
    id,
    lines,
    markdown: asString(fields.markdown),
    files,
    fences,
    referenceStatus: fields.referenceStatus === 'stale' ? 'stale' : 'fresh',
  }
}

function parseModule(value: unknown): ReferenceModule {
  const fields = asRecord(value)
  const sections = Array.isArray(fields.sections) ? fields.sections.map(parseSection) : []
  return {
    name: asString(fields.name),
    title: asString(fields.title),
    description: asString(fields.description),
    markdown: asString(fields.markdown),
    promptPath: asString(fields.promptPath),
    sections,
  }
}

export function parseReferenceModules(envelope: DocsEnvelope): ReferenceModule[] {
  return envelope.modules.map(parseModule).filter((module) => module.name.length > 0)
}

export function referenceModuleTitle(module: ReferenceModule): string {
  return module.title.length > 0 ? module.title : module.name
}
