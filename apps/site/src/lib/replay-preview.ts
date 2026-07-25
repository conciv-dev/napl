import type {ReplayFixture, TutorialCheck} from '@napl-lang/editor'
import bundle from '../fixtures/replay/preview.json'

export interface ReplayPreviewBundle {
  fixture: ReplayFixture
  checks: TutorialCheck[]
}

export const replayPreview = bundle as unknown as ReplayPreviewBundle
