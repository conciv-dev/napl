import type {ReplayFixture, TutorialCheck} from '@napl-lang/editor'
import type {ReplaySelectionRegion} from './replay-selection'
import bundle from '../fixtures/replay/preview.json'

export interface ReplayPreviewBundle {
  fixture: ReplayFixture
  checks: TutorialCheck[]
  regions: ReplaySelectionRegion[]
}

export const replayPreview = bundle as unknown as ReplayPreviewBundle
