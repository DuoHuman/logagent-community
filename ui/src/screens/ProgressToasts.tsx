// In-app toast for an unlocked achievement or a new level, shown while the
// main window is on screen (the backend sends `progress-toast` only then;
// with the window hidden it opens a small popup instead). A click opens
// Achievements. The backend also sends `navigate` when the popup is clicked.

import { useEffect, useState } from 'react';
import { Trophy, X } from 'lucide-react';
import { onEvent } from '../lib/events';
import { TOAST_EVENT, TOAST_LOCAL_EVENT, TOAST_MS, toastTexts } from '../lib/achievements';
import type { ProgressToast } from '../lib/achievements';
import { useT } from '../i18n';
import { navigate, PAGES } from '../shell/router';
import type { Page } from '../shell/router';

export function ProgressToasts() {
  const t = useT();
  const [toast, setToast] = useState<ProgressToast | null>(null);

  useEffect(() => {
    const local = (e: Event) => setToast((e as CustomEvent<ProgressToast>).detail);
    window.addEventListener(TOAST_LOCAL_EVENT, local);
    const stopToast = onEvent<ProgressToast>(TOAST_EVENT, setToast);
    const stopNav = onEvent<string>('navigate', (page) => {
      if ((PAGES as readonly string[]).includes(page)) navigate(page as Page);
    });
    return () => {
      window.removeEventListener(TOAST_LOCAL_EVENT, local);
      stopToast();
      stopNav();
    };
  }, []);

  useEffect(() => {
    if (!toast) return;
    const id = window.setTimeout(() => setToast(null), TOAST_MS);
    return () => window.clearTimeout(id);
  }, [toast]);

  if (!toast) return null;
  const x = toastTexts(toast, t);
  return (
    <div className="progress-toast-region" role="status" aria-live="polite">
      <div className="progress-toast">
        <button
          type="button"
          className="progress-toast-main"
          onClick={() => {
            setToast(null);
            navigate('achievements');
          }}
        >
          <span className="progress-toast-icon" aria-hidden="true"><Trophy size={18} /></span>
          <span className="progress-toast-text">
            <span className="progress-toast-kicker">{toast.kind === 'level' ? t('toast.level.kicker') : t('toast.achievement.kicker')}</span>
            <span className="progress-toast-title">{x.title}</span>
            <span className="progress-toast-desc">{x.description}</span>
          </span>
          {x.xp && <span className="progress-toast-xp">{x.xp}</span>}
        </button>
        <button type="button" className="progress-toast-close" aria-label={t('action.close')} onClick={() => setToast(null)}>
          <X size={14} />
        </button>
      </div>
    </div>
  );
}
