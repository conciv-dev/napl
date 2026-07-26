import {createContext, useContext, useMemo, type ReactNode} from 'react'
import type {AppTheme} from '@/server/session'

export type ResolvedTheme = 'light' | 'dark'

interface ThemeContextValue {
  theme: AppTheme
  resolvedTheme: ResolvedTheme
}

const ThemeContext = createContext<ThemeContextValue | null>(null)

export function ThemeProvider({
  theme,
  resolvedTheme,
  children,
}: {
  theme: AppTheme
  resolvedTheme: ResolvedTheme
  children: ReactNode
}) {
  const value = useMemo(() => ({theme, resolvedTheme}), [theme, resolvedTheme])
  return <ThemeContext value={value}>{children}</ThemeContext>
}

export function useResolvedTheme(): ResolvedTheme {
  const value = useContext(ThemeContext)
  return value ? value.resolvedTheme : 'light'
}

export function useThemePreference(): AppTheme {
  const value = useContext(ThemeContext)
  return value ? value.theme : 'system'
}
