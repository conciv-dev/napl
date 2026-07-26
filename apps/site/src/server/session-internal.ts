import {useSession} from '@tanstack/react-start/server'
import type {AppPrefs} from '@/server/session'

const SESSION_NAME = 'napl-prefs'
const ONE_YEAR_SECONDS = 60 * 60 * 24 * 365
const MIN_PASSWORD_LENGTH = 32

export function resolveSessionPassword(password: string | undefined): string {
  if (typeof password !== 'string' || password.length < MIN_PASSWORD_LENGTH) {
    throw new Error(
      `NAPL_SESSION_PASSWORD must be set to a string of at least ${MIN_PASSWORD_LENGTH} characters before the server can start.`,
    )
  }
  return password
}

export function requireSessionPassword(): string {
  return resolveSessionPassword(process.env.NAPL_SESSION_PASSWORD)
}

export function getAppSession() {
  return useSession<AppPrefs>({
    name: SESSION_NAME,
    password: requireSessionPassword(),
    maxAge: ONE_YEAR_SECONDS,
    cookie: {
      httpOnly: true,
      sameSite: 'lax',
      secure: !import.meta.env.DEV,
      path: '/',
    },
  })
}
