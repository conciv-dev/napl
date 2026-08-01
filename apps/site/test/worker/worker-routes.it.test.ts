import {spawn, type ChildProcess} from 'node:child_process'
import {existsSync, readFileSync} from 'node:fs'
import {resolve} from 'node:path'
import {afterAll, beforeAll, describe, expect, it} from 'vitest'
import {seedDevSessionPassword} from '../../scripts/dev-session-password.ts'

const SITE_PORT = 8792
const INSPECTOR_PORT = 9792
const ORIGIN = `http://127.0.0.1:${SITE_PORT}`
const siteRoot = resolve(import.meta.dirname, '../..')
const workerConfig = 'dist/server/wrangler.json'

let site: ChildProcess

beforeAll(async () => {
  if (!existsSync(resolve(siteRoot, workerConfig))) {
    throw new Error(`${workerConfig} is missing. Build the site first: pnpm --filter site run build`)
  }
  site = spawn(
    'pnpm',
    [
      'exec',
      'wrangler',
      'dev',
      '-c',
      workerConfig,
      '--port',
      String(SITE_PORT),
      '--inspector-port',
      String(INSPECTOR_PORT),
      '--var',
      `NAPL_SESSION_PASSWORD:${seedDevSessionPassword()}`,
    ],
    {cwd: siteRoot},
  )
  await new Promise<void>((ready, fail) => {
    const output: string[] = []
    const watch = (chunk: Buffer) => {
      output.push(String(chunk))
      if (String(chunk).includes('Ready on')) ready()
    }
    site.stdout?.on('data', watch)
    site.stderr?.on('data', watch)
    site.on('exit', () => fail(new Error(`wrangler dev exited:\n${output.join('')}`)))
  })
}, 180_000)

afterAll(() => {
  site?.kill()
})

function servedByWorker(response: Response): boolean {
  return response.headers.get('etag') === null && response.headers.get('cf-cache-status') === null
}

const INDEX_ROUTES: ReadonlySet<string> = new Set(['/docs'])

async function markdownRoutes(): Promise<string[]> {
  const response = await fetch(`${ORIGIN}/llms.txt`)
  expect(response.status).toBe(200)
  const index = await response.text()
  const docs = [...new Set([...index.matchAll(/\((\/docs[^)]*)\)/g)].flatMap((match) => match[1] ?? []))]
  return docs.map((route) => (INDEX_ROUTES.has(route) ? `${route}/index.md` : `${route}.md`))
}

describe('the built worker renders every route it serves', () => {
  it('renders the markdown of every documented page, from the worker itself', async () => {
    const routes = await markdownRoutes()
    expect(routes.length).toBeGreaterThanOrEqual(5)

    const failures = await Promise.all(
      routes.map(async (route) => {
        const response = await fetch(`${ORIGIN}${route}`)
        const body = await response.text()
        const broken = /Internal Server Error|Cannot find module|No such module|ReferenceError/i.test(body)
        if (!servedByWorker(response)) return `${route} was served as a static asset, so the worker was never exercised`
        return response.status === 200 && !broken
          ? null
          : `${route} -> ${response.status}${broken ? ' (error in body)' : ''}`
      }),
    )

    expect(failures.filter((failure) => failure !== null)).toEqual([])
  }, 180_000)

  it('renders a not-found docs page through the worker rather than crashing', async () => {
    const response = await fetch(`${ORIGIN}/docs/this-page-does-not-exist`)
    expect(servedByWorker(response)).toBe(true)
    expect(response.status).toBe(404)
    expect(await response.text()).not.toMatch(/Internal Server Error|No such module/i)
  }, 60_000)

  it('exports the query reference module to markdown without leaking JSX wrapper tags', async () => {
    const response = await fetch(`${ORIGIN}/docs/reference/query.md`)
    expect(response.status).toBe(200)
    const body = await response.text()
    expect(body).not.toContain('<ReferenceHover')
    expect(body).not.toContain('<HoverBlock')
    expect(body).toContain('`napl q` is jq over the store')
    expect(body).toContain('```bash title="read the head"')
    expect(body).toContain('> [!NOTE]')
    expect(body).toContain('Piping works by construction')
    expect(body).toContain('Pinned guarantees for this section (9):')
    expect(body).toContain('q refuses impure builtins')
    expect(body).toMatch(/\|\s*Guarantee\s*\|\s*Status\s*\|/)
  }, 60_000)

  it('pins the query reference module .md export byte for byte', async () => {
    const response = await fetch(`${ORIGIN}/docs/reference/query.md`)
    expect(response.status).toBe(200)
    const body = await response.text()
    const pinned = readFileSync(resolve(import.meta.dirname, 'query-reference-export.pin.md'), 'utf8')
    expect(body).toBe(pinned)
  }, 60_000)

  it('renders the generated reference index page and lists every module as a card', async () => {
    const response = await fetch(`${ORIGIN}/docs/reference`)
    expect(response.status).toBe(200)
    const body = await response.text()
    expect(body).toContain('Querying the store')
    expect(body).toContain('Starting a workspace')
  }, 60_000)

  it('exports the reference index page to markdown', async () => {
    const response = await fetch(`${ORIGIN}/docs/reference.md`)
    expect(response.status).toBe(200)
    expect(response.headers.get('content-type')).toContain('text/markdown')
    const body = await response.text()
    expect(body).toContain('Querying the store')
  }, 60_000)

  it('indexes reference content in search: a phrase unique to a pinned guarantee name resolves to the query page', async () => {
    const response = await fetch(`${ORIGIN}/api/search?query=${encodeURIComponent('impure builtins')}`)
    expect(response.status).toBe(200)
    const results = (await response.json()) as Array<{url?: string; content?: string}>
    const hit = results.find((result) => result.url === '/docs/reference/query')
    expect(hit).toBeDefined()
  }, 60_000)
})
