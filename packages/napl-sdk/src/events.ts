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

const takeLines = (buffered: string): {lines: string[]; rest: string} => {
  const parts = buffered.split('\n')
  const rest = parts.pop() ?? ''
  return {lines: parts.map((line) => line.replace(/\r$/, '')), rest}
}

const foldLine = (pending: {data: string}, line: string): NaplEvent | null => {
  if (line.length === 0) {
    const event = parseEvent(pending.data)
    pending.data = ''
    return event
  }
  if (line.startsWith('data:')) pending.data += line.slice('data:'.length).replace(/^ /, '')
  return null
}

export const readEventStream = async function* (body: ReadableStream<Uint8Array>): AsyncGenerator<NaplEvent> {
  const reader = body.getReader()
  const decoder = new TextDecoder()
  const pending = {data: ''}
  let buffered = ''
  try {
    while (true) {
      const {done, value} = await reader.read()
      if (done) return
      const {lines, rest} = takeLines(buffered + decoder.decode(value, {stream: true}))
      buffered = rest
      for (const line of lines) {
        const event = foldLine(pending, line)
        if (event !== null) yield event
      }
    }
  } finally {
    reader.releaseLock()
  }
}
