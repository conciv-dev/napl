import {existsSync} from 'node:fs'
import {dirname, resolve} from 'node:path'
import process from 'node:process'
import {createNapl, isDocsEnvelope, type DocsEnvelope, type Napl} from '@napl-lang/sdk'

function findRepoRoot(from: string): string {
  let dir = from
  while (true) {
    if (existsSync(resolve(dir, 'pnpm-workspace.yaml'))) return dir
    const parent = dirname(dir)
    if (parent === dir) return from
    dir = parent
  }
}

const repoRoot = findRepoRoot(process.cwd())

type ReferenceState = {
  session: Promise<Napl> | null
  resolvedSession: Napl | null
  devMode: boolean
  devModeDecided: boolean
  shutdownRegistered: boolean
}

const STATE_KEY = Symbol.for('napl.site.reference-envelope')

function referenceState(): ReferenceState {
  const host = globalThis as unknown as Record<symbol, ReferenceState | undefined>
  const existing = host[STATE_KEY]
  if (existing !== undefined) return existing
  const created: ReferenceState = {
    session: null,
    resolvedSession: null,
    devMode: false,
    devModeDecided: false,
    shutdownRegistered: false,
  }
  host[STATE_KEY] = created
  return created
}

export function setReferenceDevMode(value: boolean): void {
  const state = referenceState()
  if (state.devModeDecided) return
  state.devModeDecided = true
  state.devMode = value
}

function killResolvedSessionSync(): void {
  const state = referenceState()
  if (state.resolvedSession === null) return
  try {
    process.kill(state.resolvedSession.pid, 'SIGTERM')
  } catch {}
}

function registerShutdownHandlers(): void {
  const state = referenceState()
  if (state.shutdownRegistered) return
  state.shutdownRegistered = true
  process.once('exit', killResolvedSessionSync)
  process.once('SIGINT', () => {
    killResolvedSessionSync()
    process.exit(130)
  })
  process.once('SIGTERM', () => {
    killResolvedSessionSync()
    process.exit(143)
  })
}

function ensureSession(): Promise<Napl> {
  const state = referenceState()
  if (state.session === null) {
    registerShutdownHandlers()
    state.session = createNapl({cwd: repoRoot}).then((napl) => {
      state.resolvedSession = napl
      return napl
    })
  }
  return state.session
}

async function queryEnvelope(napl: Napl): Promise<DocsEnvelope> {
  const answer = await napl.client.q({
    expr: '.',
    output: 'markdown',
    workingTree: referenceState().devMode,
  })
  if (!isDocsEnvelope(answer)) {
    throw new Error('napl q . --output=markdown answered something that is not a docs envelope')
  }
  return answer
}

export async function fetchEnvelopeDirect(): Promise<DocsEnvelope> {
  const state = referenceState()
  if (state.session !== null) return await queryEnvelope(await state.session)
  const napl = await createNapl({cwd: repoRoot})
  try {
    return await queryEnvelope(napl)
  } finally {
    await napl.close()
  }
}

export async function subscribeReferenceEvents(onEvent: () => void, signal: AbortSignal): Promise<void> {
  const napl = await ensureSession()
  try {
    for await (const _event of napl.client.events({signal})) onEvent()
  } catch (error) {
    if (!signal.aborted) throw error
  } finally {
    await closeReferenceEnvelope()
  }
}

export async function closeReferenceEnvelope(): Promise<void> {
  const state = referenceState()
  if (state.session === null) return
  const napl = await state.session
  state.session = null
  state.resolvedSession = null
  await napl.close()
}
