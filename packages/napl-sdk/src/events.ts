export type NaplEvent =
  | {readonly kind: 'store'; readonly head: string | null}
  | {readonly kind: 'prompt'; readonly promptPath: string}

export const isNaplEvent = (value: unknown): value is NaplEvent => {
  if (typeof value !== 'object' || value === null) return false
  const fields: Record<string, unknown> = {...value}
  if (fields.kind === 'store') return typeof fields.head === 'string' || fields.head === null
  if (fields.kind === 'prompt') return typeof fields.promptPath === 'string'
  return false
}

const parseEvent = (data: string): NaplEvent | null => {
  if (data.length === 0) return null
  try {
    const parsed: unknown = JSON.parse(data)
    return isNaplEvent(parsed) ? parsed : null
  } catch {
    return null
  }
}

export const readEventStream = async function* (body: ReadableStream<Uint8Array>): AsyncGenerator<NaplEvent> {
  const reader = body.getReader()
  const decoder = new TextDecoder()
  let buffered = ''
  let data = ''
  try {
    while (true) {
      const {done, value} = await reader.read()
      if (done) return
      buffered += decoder.decode(value, {stream: true})
      while (true) {
        const end = buffered.indexOf('\n')
        if (end === -1) break
        const line = buffered.slice(0, end).replace(/\r$/, '')
        buffered = buffered.slice(end + 1)
        if (line.length === 0) {
          const event = parseEvent(data)
          data = ''
          if (event !== null) yield event
          continue
        }
        if (line.startsWith(':')) continue
        if (line.startsWith('data:')) {
          data += line.slice('data:'.length).replace(/^ /, '')
        }
      }
    }
  } finally {
    reader.releaseLock()
  }
}
