import type {NaplDocument} from './ast-types'

export type LineRange = [number, number]

export interface AttributionSlice {
  promptLines: LineRange
  file: string
  lines: LineRange
  note: string
  gen: number
}

export type MaplKind = 'note' | 'ambiguity' | 'assumption' | 'no-op'

export interface MaplRecord {
  promptLines: LineRange
  kind: MaplKind
  severity: 'error' | 'warning' | 'info'
  text: string
}

export interface DriftRange {
  promptLines: LineRange
  summary: string
}

export type DriftSide = 'prompt' | 'code'

export interface DriftReport {
  drifted: boolean
  side: DriftSide
  banner: string
  promptRanges: DriftRange[]
}

export interface RenderedDocMeta {
  module: string
  target: string
  targets: string[]
  deps: string[]
  promptPath: string
  promptFile: string
  astVersion: number
  gen: number
  summary: string
}

export interface RenderedDocFixture {
  meta: RenderedDocMeta
  document: NaplDocument
  attribution: AttributionSlice[] | null
  mapl: MaplRecord[] | null
  drift: DriftReport | null
}

export const LAYER_KEYS = ['attribution', 'mapl', 'directives', 'drift'] as const

export type LayerKey = (typeof LAYER_KEYS)[number]

export type LayerVisibility = Readonly<Record<LayerKey, boolean>>
