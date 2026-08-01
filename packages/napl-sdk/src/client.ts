import type {operations} from './generated/openapi.ts'
import {readEventStream, type NaplEvent} from './events.ts'

type DocQuery = NonNullable<operations['get_doc']['parameters']['query']>
type MarkdownQuery = NonNullable<operations['get_docs_markdown']['parameters']['query']>

export type DocOptions = {
  readonly workingTree?: DocQuery['workingTree']
  readonly signal?: AbortSignal
}

export type MarkdownOptions = {
  readonly workingTree?: MarkdownQuery['workingTree']
  readonly modules?: readonly NonNullable<MarkdownQuery['module']>[]
  readonly signal?: AbortSignal
}

export type DocsEnvelope = {
  readonly docsVersion: number
  readonly head: string | null
  readonly modules: readonly unknown[]
}

export type NaplClient = {
  readonly baseUrl: string
  readonly doc: (options?: DocOptions) => Promise<unknown>
  readonly docsMarkdown: (options?: MarkdownOptions) => Promise<DocsEnvelope>
  readonly openapi: (options?: {readonly signal?: AbortSignal}) => Promise<unknown>
  readonly events: (options?: {readonly signal?: AbortSignal}) => AsyncGenerator<NaplEvent>
}

export type NaplClientOptions = {
  readonly baseUrl: string
  readonly fetch?: typeof globalThis.fetch
}

export type NaplServerError = Error & {
  readonly status: number
  readonly body: unknown
}

export const isNaplServerError = (value: unknown): value is NaplServerError =>
  value instanceof Error && value.name === 'NaplServerError'

const serverError = (status: number, detail: string, body: unknown): NaplServerError =>
  Object.assign(new Error(detail), {name: 'NaplServerError', status, body})

const detailOf = (body: unknown, status: number): string => {
  if (typeof body === 'object' && body !== null) {
    const fields: Record<string, unknown> = {...body}
    if (typeof fields.detail === 'string') return fields.detail
  }
  return `the napl server answered ${String(status)}`
}

export const isDocsEnvelope = (value: unknown): value is DocsEnvelope => {
  if (typeof value !== 'object' || value === null) return false
  const fields: Record<string, unknown> = {...value}
  return (
    typeof fields.docsVersion === 'number' &&
    (typeof fields.head === 'string' || fields.head === null) &&
    Array.isArray(fields.modules)
  )
}

export const createNaplClient = (options: NaplClientOptions): NaplClient => {
  const baseUrl = options.baseUrl.replace(/\/$/, '')
  const call = options.fetch ?? globalThis.fetch

  const request = async (route: string, query: URLSearchParams, signal?: AbortSignal): Promise<Response> => {
    const suffix = query.size === 0 ? '' : `?${query.toString()}`
    const response = await call(`${baseUrl}${route}${suffix}`, {signal})
    if (response.ok) return response
    const body: unknown = await response.json().catch(() => null)
    throw serverError(response.status, detailOf(body, response.status), body)
  }

  const json = async (route: string, query: URLSearchParams, signal?: AbortSignal): Promise<unknown> => {
    const response = await request(route, query, signal)
    return response.json()
  }

  const workingTreeQuery = (workingTree?: boolean): URLSearchParams => {
    const query = new URLSearchParams()
    if (workingTree === true) query.set('workingTree', 'true')
    return query
  }

  return {
    baseUrl,
    doc: (given = {}) => json('/doc', workingTreeQuery(given.workingTree), given.signal),
    docsMarkdown: async (given = {}) => {
      const query = workingTreeQuery(given.workingTree)
      for (const module of given.modules ?? []) query.append('module', module)
      const envelope = await json('/docs/markdown', query, given.signal)
      if (!isDocsEnvelope(envelope)) {
        throw new Error('the markdown route answered something that is not a docs envelope')
      }
      return envelope
    },
    openapi: (given = {}) => json('/openapi.json', new URLSearchParams(), given.signal),
    events: async function* (given = {}) {
      const response = await request('/events', new URLSearchParams(), given.signal)
      if (response.body === null) throw new Error('the event stream carried no body')
      yield* readEventStream(response.body)
    },
  }
}
