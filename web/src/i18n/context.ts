import { createContext, useContext } from 'react'
import type { Locale, TranslationKey } from './translations'

export type I18nContextValue = {
  locale: Locale
  setLocale: (loc: Locale) => void
  toggleLocale: () => void
  t: (key: TranslationKey) => string
}

export const I18nContext = createContext<I18nContextValue | null>(null)

export function useI18n(): I18nContextValue {
  const ctx = useContext(I18nContext)
  if (!ctx) throw new Error('useI18n must be used inside I18nProvider')
  return ctx
}
