import type {SessionStore} from '../session-store'
import {createTutorialDraftStore, type TutorialDraftStore} from './draft-store'

const TUTORIAL_DRAFTS_OWNER = 'tutorial-drafts'

const stores = new WeakMap<SessionStore, TutorialDraftStore>()

export function getTutorialDraftStore(session: SessionStore): TutorialDraftStore {
  const existing = stores.get(session)
  if (existing) return existing
  const store = session.registerSlice(TUTORIAL_DRAFTS_OWNER, createTutorialDraftStore())
  stores.set(session, store)
  return store
}
