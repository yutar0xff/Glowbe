import { useEffect, useState, type ReactNode } from 'react'
import { I18nContext } from './context'
import { translations, type Locale, type TranslationKey } from './translations'

const STORAGE_KEY = 'glowbe.locale.v2'

function detectDefaultLocale(): Locale {
  try {
    const saved = localStorage.getItem(STORAGE_KEY)
    if (saved === 'ja' || saved === 'en') return saved
  } catch {
    /* ignore */
  }
  if (typeof navigator !== 'undefined' && navigator.language.toLowerCase().startsWith('ja')) {
    return 'ja'
  }
  return 'en'
}

export function I18nProvider({ children }: { children: ReactNode }) {
  const [locale, setLocaleState] = useState<Locale>(detectDefaultLocale)

  useEffect(() => {
    document.documentElement.lang = locale
  }, [locale])

  const setLocale = (loc: Locale) => {
    setLocaleState(loc)
    try {
      localStorage.setItem(STORAGE_KEY, loc)
    } catch {
      /* ignore */
    }
  }

  const toggleLocale = () => {
    setLocale(locale === 'ja' ? 'en' : 'ja')
  }

  const t = (key: TranslationKey): string => translations[locale][key] ?? translations.en[key]

  return (
    <I18nContext.Provider value={{ locale, setLocale, toggleLocale, t }}>
      {children}
    </I18nContext.Provider>
  )
}
