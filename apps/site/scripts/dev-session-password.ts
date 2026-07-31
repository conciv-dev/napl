import {randomBytes} from 'node:crypto'

export function seedDevSessionPassword(): string {
  process.env.NAPL_SESSION_PASSWORD ??= randomBytes(24).toString('hex')
  return process.env.NAPL_SESSION_PASSWORD
}
