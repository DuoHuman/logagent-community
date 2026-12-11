// Light / dark theme: follows the system, with a manual override.
// The resolved theme is written to <html data-theme="light|dark">.

import { createContext, useCallback, useContext, useEffect, useMemo, useState } from 'react';
import type { ReactNode } from 'react';
import { PREF_THEME, readPref, writePref } from '../lib/storage';

export type Theme = 'light' | 'dark';
export type ThemePref = Theme | 'system';

const QUERY = '(prefers-color-scheme: dark)';

function systemTheme(): Theme {
  try {
    return window.matchMedia(QUERY).matches ? 'dark' : 'light';
  } catch {
    return 'light';
  }
}

function readThemePref(): ThemePref {
  const v = readPref(PREF_THEME);
  return v === 'light' || v === 'dark' ? v : 'system';
}

interface ThemeValue {
  pref: ThemePref;
  theme: Theme;
  setPref: (p: ThemePref) => void;
}

const ThemeContext = createContext<ThemeValue | null>(null);

export function ThemeProvider({ children }: { children: ReactNode }) {
  const [pref, setPrefState] = useState<ThemePref>(readThemePref);
  const [system, setSystem] = useState<Theme>(systemTheme);

  useEffect(() => {
    let mq: MediaQueryList;
    try {
      mq = window.matchMedia(QUERY);
    } catch {
      return;
    }
    const onChange = (e: MediaQueryListEvent) => setSystem(e.matches ? 'dark' : 'light');
    mq.addEventListener('change', onChange);
    return () => mq.removeEventListener('change', onChange);
  }, []);

  const theme: Theme = pref === 'system' ? system : pref;

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  const setPref = useCallback((p: ThemePref) => {
    writePref(PREF_THEME, p === 'system' ? null : p);
    setPrefState(p);
  }, []);

  const value = useMemo(() => ({ pref, theme, setPref }), [pref, theme, setPref]);
  return <ThemeContext.Provider value={value}>{children}</ThemeContext.Provider>;
}

export function useTheme(): ThemeValue {
  const v = useContext(ThemeContext);
  if (!v) throw new Error('useTheme outside ThemeProvider');
  return v;
}
