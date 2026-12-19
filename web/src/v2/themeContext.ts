import { createContext, useContext } from 'react'

export type ThemeMode = 'dark' | 'light' | 'system'

export type ThemeContextValue = {
  theme: ThemeMode
  resolved: 'dark' | 'light'
  setTheme: (mode: ThemeMode) => void
  toggleTheme: () => void
}

export const ThemeContext = createContext<ThemeContextValue | null>(null)

export function useTheme(): ThemeContextValue {
  const ctx = useContext(ThemeContext)
  if (!ctx) throw new Error('useTheme must be used inside ThemeProvider')
  return ctx
}
