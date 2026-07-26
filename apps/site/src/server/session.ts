import {createServerFn} from '@tanstack/react-start'
import {getAppSession, requireSessionPassword} from '@/server/session-internal'

export type AppTheme = 'light' | 'dark' | 'system'

export interface AppPrefs {
  theme: AppTheme
  hintDismissed: boolean
}

export type PrefsUpdate = Partial<AppPrefs>

export const DEFAULT_PREFS: AppPrefs = {theme: 'system', hintDismissed: false}

function isRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
}

function isAppTheme(value: unknown): value is AppTheme {
  return value === 'light' || value === 'dark' || value === 'system'
}

export function normalizePrefs(data: unknown): AppPrefs {
  if (!isRecord(data)) return DEFAULT_PREFS
  return {
    theme: isAppTheme(data.theme) ? data.theme : DEFAULT_PREFS.theme,
    hintDismissed: data.hintDismissed === true,
  }
}

export function validatePrefsUpdate(input: unknown): PrefsUpdate {
  if (!isRecord(input)) return {}
  const update: PrefsUpdate = {}
  if (isAppTheme(input.theme)) update.theme = input.theme
  if (typeof input.hintDismissed === 'boolean') update.hintDismissed = input.hintDismissed
  return update
}

export const getPrefs = createServerFn({method: 'GET'}).handler(async (): Promise<AppPrefs> => {
  requireSessionPassword()
  try {
    const session = await getAppSession()
    return normalizePrefs(session.data)
  } catch {
    return DEFAULT_PREFS
  }
})

export const updatePrefs = createServerFn({method: 'POST'})
  .validator(validatePrefsUpdate)
  .handler(async ({data}): Promise<AppPrefs> => {
    const session = await getAppSession()
    const next = normalizePrefs({...session.data, ...data})
    await session.update(next)
    return next
  })
