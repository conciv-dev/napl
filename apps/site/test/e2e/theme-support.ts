import type {Page} from 'playwright'

export type StorageSnapshot = {
  local: {length: number; keys: string[]}
  session: {length: number; keys: string[]}
}

export const PRE_PAINT_MARKER = "matchMedia('(prefers-color-scheme: dark)')"

export function isDark(page: Page): Promise<boolean> {
  return page.evaluate(() => document.documentElement.classList.contains('dark'))
}

export function readStorage(page: Page): Promise<StorageSnapshot> {
  return page.evaluate(() => ({
    local: {length: window.localStorage.length, keys: Object.keys(window.localStorage)},
    session: {length: window.sessionStorage.length, keys: Object.keys(window.sessionStorage)},
  }))
}

const APPLICATION_STORAGE_PATTERN = /theme|prefs|colou?r-scheme|scheme|dark-mode|napl|progress|draft|hint/i

const SANCTIONED_STORAGE_PATTERN = /^tsr-scroll-restoration/

export function applicationStorageKeys(storage: StorageSnapshot): string[] {
  return [...storage.local.keys, ...storage.session.keys].filter(
    (key) => !SANCTIONED_STORAGE_PATTERN.test(key) && APPLICATION_STORAGE_PATTERN.test(key),
  )
}

export function readDocumentCookie(page: Page): Promise<string> {
  return page.evaluate(() => document.cookie)
}

export function cookieHeader(cookies: ReadonlyArray<{name: string; value: string}>): string {
  return cookies.map((cookie) => `${cookie.name}=${cookie.value}`).join('; ')
}

export async function fetchHtml(
  origin: string,
  path: string,
  cookie?: string,
): Promise<{status: number; html: string}> {
  const headers: Record<string, string> = {accept: 'text/html'}
  if (cookie) headers.cookie = cookie
  const response = await fetch(`${origin}${path}`, {headers})
  return {status: response.status, html: await response.text()}
}
