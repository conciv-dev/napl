import {createRouter as createTanStackRouter} from '@tanstack/react-router'
import {QueryClient, QueryClientProvider} from '@tanstack/react-query'
import {routeTree} from './routeTree.gen'
import {NotFound} from '@/components/not-found'
import {createSessionStore} from '@/lib/session-store'
import type {RouterContext} from '@/lib/router-context'

export function getRouter() {
  const queryClient = new QueryClient({
    defaultOptions: {queries: {staleTime: 60_000}},
  })
  const sessionStore = createSessionStore()
  const context: RouterContext = {queryClient, sessionStore}

  return createTanStackRouter({
    routeTree,
    context,
    defaultPreload: 'intent',
    scrollRestoration: true,
    defaultNotFoundComponent: NotFound,
    Wrap: ({children}) => <QueryClientProvider client={queryClient}>{children}</QueryClientProvider>,
  })
}
