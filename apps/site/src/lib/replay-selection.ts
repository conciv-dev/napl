import type {AttributionSelection} from '@napl-lang/editor'

export interface ReplaySelectionRegion {
  genId: string
  generatedRangeId: string
  promptSentenceId: string
  nodeId: string
  file: string
  genLines: [number, number]
  promptLines: [number, number]
  sentence: string
  note: string
}

export const selectionForRegion = (region: ReplaySelectionRegion): AttributionSelection => ({
  generatedRangeId: region.generatedRangeId,
  promptSentenceId: region.promptSentenceId,
  genId: region.genId,
})

export const regionsForNode = (regions: ReplaySelectionRegion[], nodeId: string): ReplaySelectionRegion[] =>
  regions.filter((region) => region.nodeId === nodeId)

export const regionAtGeneratedLine = (
  regions: ReplaySelectionRegion[],
  file: string,
  docLine1: number,
): ReplaySelectionRegion | null =>
  regions.find((region) => region.file === file && docLine1 >= region.genLines[0] && docLine1 <= region.genLines[1]) ??
  null

export const regionAtPromptLine = (regions: ReplaySelectionRegion[], docLine1: number): ReplaySelectionRegion | null =>
  regions.find((region) => docLine1 >= region.promptLines[0] && docLine1 <= region.promptLines[1]) ?? null
