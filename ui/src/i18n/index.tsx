// A tiny i18n layer: flat-key JSON per language, t() with {name}
// interpolation, language follows the system unless overridden.
//
// The choice is stored in config.json (`language`), so the tray and the
// break window use it too. localStorage keeps a copy for a fast first
// paint and for running without a backend; an older localStorage-only
// choice is moved into the config once.

import { createContext, useCallback, useContext, useEffect, useMemo, useState } from 'react';
import type { ReactNode } from 'react';
import en from './locales/en.json';
import ru from './locales/ru.json';
import { PREF_LANG, readPref, writePref } from '../lib/storage';
import { getConfig, setLanguage } from '../api/commands';

export type Lang = 'en' | 'ru';
export type LangPref = Lang | 'system';
export type TVars = Record<string, string | number>;
export type TFunction = (key: string, vars?: TVars) => string;

type Dict = Record<string, string>;
export const DICTS: Record<Lang, Dict> = { en, ru };
export const LANGS: Lang[] = ['en', 'ru'];

export function systemLang(): Lang {
  const list = typeof navigator !== 'undefined' ? navigator.languages ?? [navigator.language] : [];
  for (const l of list) {
    const base = (l ?? '').toLowerCase().split('-')[0];
    if (base === 'ru') return 'ru';
    if (base === 'en') return 'en';
  }
  return 'en';
}

export function translate(lang: Lang, key: string, vars?: TVars): string {
  const text = DICTS[lang][key] ?? DICTS.en[key] ?? key;
  if (!vars) return text;
  return text.replace(/\{(\w+)\}/g, (m, name: string) =>
    name in vars ? String(vars[name]) : m,
  );
}

interface I18nValue {
  lang: Lang;
  pref: LangPref;
  setPref: (p: LangPref) => void;
  t: TFunction;
  /** BCP 47 locale for Intl formatting. */
  locale: string;
}

const I18nContext = createContext<I18nValue | null>(null);

function readLangPref(): LangPref {
  const v = readPref(PREF_LANG);
  return v === 'en' || v === 'ru' ? v : 'system';
}

export function I18nProvider({ children }: { children: ReactNode }) {
  const [pref, setPrefState] = useState<LangPref>(readLangPref);
  const lang: Lang = pref === 'system' ? systemLang() : pref;

  const setPref = useCallback((p: LangPref) => {
    writePref(PREF_LANG, p === 'system' ? null : p);
    setPrefState(p);
    setLanguage(p).catch(() => undefined);
  }, []);

  // Take the stored choice from the config (or move the local one there).
  useEffect(() => {
    let alive = true;
    getConfig()
      .then((c) => {
        if (!alive) return;
        const stored = c.language;
        if (stored !== 'system' && stored !== 'en' && stored !== 'ru') return;
        const local = readLangPref();
        if (stored === 'system' && local !== 'system') {
          setLanguage(local).catch(() => undefined);
          return;
        }
        writePref(PREF_LANG, stored === 'system' ? null : stored);
        setPrefState(stored);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);

  const value = useMemo<I18nValue>(
    () => ({
      lang,
      pref,
      setPref,
      t: (key, vars) => translate(lang, key, vars),
      locale: lang === 'ru' ? 'ru-RU' : 'en-GB',
    }),
    [lang, pref, setPref],
  );
  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nValue {
  const v = useContext(I18nContext);
  if (!v) throw new Error('useI18n outside I18nProvider');
  return v;
}

export function useT(): TFunction {
  return useI18n().t;
}
