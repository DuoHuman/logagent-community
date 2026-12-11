// The small popup window for a progress toast while the main window is
// hidden. It shows the toast the backend holds (get_progress_toast), in the
// language the backend sends, and follows `progress-toast` for the next
// one. A click opens Achievements in the main window.

import React, { useEffect, useState } from 'react';
import ReactDOM from 'react-dom/client';
import { Trophy, X } from 'lucide-react';
import '@fontsource/inter/400.css';
import '@fontsource/inter/500.css';
import '@fontsource/inter/600.css';
import '../theme/tokens.css';
import '../theme/base.css';
import '../screens/screens.css';
import { call } from '../api/invoke';
import { translate } from '../i18n';
import type { TVars } from '../i18n';
import { onEvent } from '../lib/events';
import { PREF_THEME, readPref } from '../lib/storage';
import { TOAST_EVENT, toastTexts } from '../lib/achievements';
import type { ProgressToast } from '../lib/achievements';

function theme(): 'light' | 'dark' {
  const p = readPref(PREF_THEME);
  if (p === 'light' || p === 'dark') return p;
  return window.matchMedia?.('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
}

function Popup() {
  const [toast, setToast] = useState<ProgressToast | null>(null);
  useEffect(() => {
    call<ProgressToast | null>('get_progress_toast').then(setToast).catch(() => undefined);
    return onEvent<ProgressToast>(TOAST_EVENT, setToast);
  }, []);
  if (!toast) return null;
  const t = (key: string, vars?: TVars) => translate(toast.language, key, vars);
  document.documentElement.lang = toast.language;
  const x = toastTexts(toast, t);
  return (
    <div className="progress-toast progress-toast-popup">
      <button type="button" className="progress-toast-main" onClick={() => void call('open_achievements').catch(() => undefined)}>
        <span className="progress-toast-icon" aria-hidden="true"><Trophy size={18} /></span>
        <span className="progress-toast-text">
          <span className="progress-toast-kicker">{toast.kind === 'level' ? t('toast.level.kicker') : t('toast.achievement.kicker')}</span>
          <span className="progress-toast-title">{x.title}</span>
          <span className="progress-toast-desc">{x.description}</span>
        </span>
        {x.xp && <span className="progress-toast-xp">{x.xp}</span>}
      </button>
      <button type="button" className="progress-toast-close" aria-label={t('action.close')} onClick={() => void call('dismiss_progress_toast').catch(() => undefined)}>
        <X size={14} />
      </button>
    </div>
  );
}

document.documentElement.dataset.theme = theme();
ReactDOM.createRoot(document.getElementById('toast-root')!).render(
  <React.StrictMode>
    <Popup />
  </React.StrictMode>,
);
