import type {ReplayFixture, TutorialCheck} from '@napl-lang/editor'
import type {ReplaySelectionRegion} from './replay-selection'
import {buildReplayGraph, previewChecks, previewRegions} from './replay/preview-graph'

export interface ReplayPreviewBundle {
  fixture: ReplayFixture
  checks: TutorialCheck[]
  regions: ReplaySelectionRegion[]
}

export const replayPreview: ReplayPreviewBundle = {
  fixture: buildReplayGraph(),
  checks: previewChecks(),
  regions: previewRegions(),
}
