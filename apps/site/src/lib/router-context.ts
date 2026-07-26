import type {QueryClient} from '@tanstack/react-query'
import type {SessionStore} from './session-store'

export interface RouterContext {
  queryClient: QueryClient
  sessionStore: SessionStore
}
