import type {DocRange, NaplDocument} from './ast-types'
import type {AttributionSlice, DriftRange, LineRange, MaplRecord} from './layer-inputs'

export function bodyLineOffset(document: NaplDocument): number {
  return document.frontmatter ? document.frontmatter.line_end : 0
}

export function toBodyRange(range: DocRange, offset: number): LineRange {
  return [range.line_start - offset, range.line_end - offset]
}

function overlaps(a: LineRange, b: LineRange): boolean {
  return a[0] <= b[1] && b[0] <= a[1]
}

export function attributionForRange(
  attribution: readonly AttributionSlice[] | null,
  bodyRange: LineRange,
): AttributionSlice[] {
  if (!attribution) return []
  return attribution.filter((slice) => overlaps(slice.promptLines, bodyRange))
}

export function maplForRange(mapl: readonly MaplRecord[] | null, bodyRange: LineRange): MaplRecord[] {
  if (!mapl) return []
  return mapl.filter((record) => overlaps(record.promptLines, bodyRange))
}

export function driftForRange(ranges: readonly DriftRange[] | null, bodyRange: LineRange): DriftRange[] {
  if (!ranges) return []
  return ranges.filter((range) => overlaps(range.promptLines, bodyRange))
}

export function sliceLabel(slice: AttributionSlice): string {
  const [start, end] = slice.lines
  const location = start === end ? `${slice.file}:${start}` : `${slice.file}:${start}-${end}`
  return `${location} (gen ${slice.gen})`
}
