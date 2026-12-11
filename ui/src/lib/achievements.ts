// Achievement texts in the interface language, keyed by achievement id
// (`ach.<id>.title`, `ach.<id>.desc`). The backend's English text is the
// fallback for an id without a translation.

import type { TFunction } from '../i18n';

function lookup(t: TFunction, key: string, fallback: string): string {
  const v = t(key);
  return v === key ? fallback : v;
}

export function achievementTitle(id: string, fallback: string, t: TFunction): string {
  return lookup(t, `ach.${id}.title`, fallback);
}

export function achievementDescription(id: string, fallback: string, t: TFunction): string {
  return lookup(t, `ach.${id}.desc`, fallback);
}

/** gamification::toast::ProgressToast */
export interface ProgressToast {
  seq: number;
  kind: 'achievement' | 'level';
  id: string;
  title: string;
  description: string;
  xp: number;
  level: number | null;
  language: 'en' | 'ru';
}

/** Localized title and description of a toast. */
export function toastTexts(p: ProgressToast, t: TFunction): { title: string; description: string; xp: string } {
  if (p.kind === 'level') {
    return {
      title: t('toast.level.title', { n: p.level ?? 0 }),
      description: t('toast.level.desc', { xp: p.xp }),
      xp: '',
    };
  }
  return {
    title: achievementTitle(p.id, p.title, t),
    description: achievementDescription(p.id, p.description, t),
    xp: t('toast.xp', { n: p.xp }),
  };
}

export const TOAST_EVENT = 'progress-toast';
/** The same toast inside the page (mock mode has no backend events). */
export const TOAST_LOCAL_EVENT = 'lac:progress-toast';
export const TOAST_MS = 6000;
