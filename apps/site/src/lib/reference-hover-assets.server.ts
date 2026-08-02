import type {ReferenceFence, ReferenceFile} from './reference-envelope-types'
import type {ReferenceSource} from './reference-sources'

const WHOLE_FILE_PREVIEW_LINES = 40

function truncate(excerpt: string, limit: number): {code: string; truncatedAtLine: number | null} {
  const lines = excerpt.split('\n')
  if (lines.length <= limit) return {code: excerpt, truncatedAtLine: null}
  return {code: lines.slice(0, limit).join('\n'), truncatedAtLine: limit}
}

function specificity(file: ReferenceFile): number {
  if (file.claim === 'whole' || !file.lines) return Number.POSITIVE_INFINITY
  return file.lines[1] - file.lines[0]
}

function fileIdentity(file: ReferenceFile): string {
  return `${file.path}:${file.lines ? file.lines.join('-') : 'whole'}`
}

function dedupeFiles(files: readonly ReferenceFile[]): ReferenceFile[] {
  const seen = new Set<string>()
  const out: ReferenceFile[] = []
  for (const file of files) {
    const identity = fileIdentity(file)
    if (seen.has(identity)) continue
    seen.add(identity)
    out.push(file)
  }
  return out
}

function toSource(file: ReferenceFile, stale: boolean): ReferenceSource {
  if (file.excerpt.length === 0) {
    return {path: file.path, lines: file.lines, code: null, stale, truncated: false, truncatedAtLine: null}
  }
  const {code, truncatedAtLine} =
    file.claim === 'whole'
      ? truncate(file.excerpt, WHOLE_FILE_PREVIEW_LINES)
      : {code: file.excerpt, truncatedAtLine: null}
  return {path: file.path, lines: file.lines, code, stale, truncated: truncatedAtLine !== null, truncatedAtLine}
}

export function referenceFenceSources(fence: ReferenceFence): ReferenceSource[] {
  const staleness = new Map<string, boolean>()
  const files: ReferenceFile[] = []
  for (const source of fence.sources) {
    for (const file of source.files) {
      files.push(file)
      const identity = fileIdentity(file)
      const stale = source.referenceStatus === 'stale'
      staleness.set(identity, (staleness.get(identity) ?? false) || stale)
    }
  }
  return dedupeFiles(files)
    .filter((file) => file.path.length > 0)
    .toSorted((a, b) => specificity(a) - specificity(b))
    .map((file) => toSource(file, staleness.get(fileIdentity(file)) ?? false))
}
