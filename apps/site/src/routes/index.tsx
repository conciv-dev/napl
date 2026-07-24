import {createFileRoute} from '@tanstack/react-router'
import {createServerFn} from '@tanstack/react-start'
import {LandingPage} from '@/components/landing/landing-page'
import type {HeroFallbackData} from '@/components/playground/playground-static'

const loadHero = createServerFn({method: 'GET'}).handler(async (): Promise<HeroFallbackData> => {
  const {loadShowcaseModule} = await import('@/lib/fixtures')
  const module = await loadShowcaseModule('greeting')
  return {
    module: module.module,
    promptFile: module.prompt.file,
    promptContent: module.prompt.content,
    generated: module.files.map((file) => ({name: file.path, content: file.content})),
    maplFile: module.maplContent.trim().length > 0 ? module.maplFile : null,
  }
})

export const Route = createFileRoute('/')({
  loader: () => loadHero(),
  component: Home,
})

function Home() {
  const hero = Route.useLoaderData()
  return <LandingPage hero={hero} />
}
