import {createNaplClient, type NaplClient} from './client.ts'
import {startNaplServe, type Announcement} from './serve-process.ts'

export type CreateNaplOptions = {
  readonly cwd: string
  readonly binary?: string
  readonly port?: number
}

export type Napl = {
  readonly client: NaplClient
  readonly announcement: Announcement
  readonly pid: number
  readonly close: () => Promise<void>
}

export const createNapl = async (options: CreateNaplOptions): Promise<Napl> => {
  const server = await startNaplServe(options)
  return {
    client: createNaplClient({baseUrl: server.baseUrl}),
    announcement: server.announcement,
    pid: server.pid,
    close: server.close,
  }
}
