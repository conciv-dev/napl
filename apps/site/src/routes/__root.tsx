import {createRootRouteWithContext, HeadContent, Outlet, Scripts} from '@tanstack/react-router'
import appCss from '@/styles/app.css?url'
import {RootProvider} from 'fumadocs-ui/provider/tanstack'
import type {RouterContext} from '@/lib/router-context'
import {getPrefs} from '@/server/session'
import {useSystemTheme} from '@/lib/system-theme'
import {ThemeProvider} from '@/components/theme/theme-context'
import {ThemePreloadScript} from '@/components/theme/theme-preload-script'
import {canonicalUrl} from '@/lib/seo'

const TITLE = 'NAPL: Not a Programming Language'
const DESCRIPTION =
  'NAPL makes the prompt the source of truth. A coding agent generates and locks per-target code from your English, attributed line by line, gated by tests.'

export const Route = createRootRouteWithContext<RouterContext>()({
  head: ({matches}) => {
    const url = canonicalUrl(matches)
    return {
      meta: [
        {charSet: 'utf-8'},
        {name: 'viewport', content: 'width=device-width, initial-scale=1'},
        {title: TITLE},
        {name: 'description', content: DESCRIPTION},
        {name: 'theme-color', content: '#6d5efc'},

        {property: 'og:type', content: 'website'},
        {property: 'og:site_name', content: 'NAPL'},
        {property: 'og:title', content: TITLE},
        {property: 'og:description', content: DESCRIPTION},
        {property: 'og:url', content: url},
        {property: 'og:locale', content: 'en_US'},

        {name: 'twitter:card', content: 'summary_large_image'},
        {name: 'twitter:title', content: TITLE},
        {name: 'twitter:description', content: DESCRIPTION},
      ],
      links: [
        {rel: 'stylesheet', href: appCss},
        {rel: 'canonical', href: url},
        {rel: 'icon', href: '/favicon.svg', type: 'image/svg+xml'},
        {rel: 'apple-touch-icon', href: '/favicon.svg'},
      ],
    }
  },
  loader: async () => {
    const prefs = await getPrefs()
    return {theme: prefs.theme}
  },
  component: RootComponent,
})

function RootComponent() {
  const {theme} = Route.useLoaderData()
  const systemTheme = useSystemTheme()
  const resolvedTheme = theme === 'system' ? systemTheme : theme

  return (
    <html lang="en" className={resolvedTheme === 'dark' ? 'dark' : undefined} suppressHydrationWarning>
      <head>
        <HeadContent />
        {theme === 'system' ? <ThemePreloadScript /> : null}
      </head>
      <body className="flex flex-col min-h-screen">
        <ThemeProvider theme={theme} resolvedTheme={resolvedTheme}>
          <RootProvider theme={{enabled: false}}>
            <Outlet />
          </RootProvider>
        </ThemeProvider>
        <Scripts />
      </body>
    </html>
  )
}
