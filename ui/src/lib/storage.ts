// localStorage wrapped so a blocked or missing storage never breaks the UI.
// Used only for per-user UI preferences (theme, language, onboarding flag).

export function readPref(key: string): string | null {
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
}

export function writePref(key: string, value: string | null): void {
  try {
    if (value === null) window.localStorage.removeItem(key);
    else window.localStorage.setItem(key, value);
  } catch {
    /* storage unavailable: the preference lasts for this session only */
  }
}

export const PREF_THEME = 'lac.theme';
export const PREF_LANG = 'lac.lang';
// The onboarding flag and the language now live in config.json; these keys
// are read once to move an older value there, and as a fallback without a
// backend.
export const PREF_ONBOARDED = 'lac.onboarded';
