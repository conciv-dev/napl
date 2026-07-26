const PROMPT_ALIAS = '\u{1F9D1}'
const REPLY_ALIAS = '\u{1F916}'

export function displayTabName(name: string): string {
  if (name.endsWith('.napl')) return `${name.slice(0, -5)}.${PROMPT_ALIAS}`
  if (name.endsWith('.mapl')) return `${name.slice(0, -5)}.${REPLY_ALIAS}`
  return name
}
