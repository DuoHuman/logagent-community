// Achievement and level toasts: localized by achievement id with the
// backend text as fallback; a click opens Achievements; they close by
// themselves.

import { act, fireEvent, render, screen } from '@testing-library/react';
import { I18nProvider, translate } from '../i18n';
import { ProgressToasts } from '../screens/ProgressToasts';
import { achievementTitle, TOAST_LOCAL_EVENT, TOAST_MS, toastTexts } from '../lib/achievements';
import type { ProgressToast } from '../lib/achievements';

const firstBreak: ProgressToast = {
  seq: 1, kind: 'achievement', id: 'first_break', title: 'First pause',
  description: 'Complete your first break', xp: 15, level: null, language: 'ru',
};

describe('achievement texts', () => {
  it('uses the translation by id, else the backend text', () => {
    const ru = (k: string) => translate('ru', k);
    expect(achievementTitle('first_break', 'First pause', ru)).toBe('Первая пауза');
    expect(achievementTitle('brand_new', 'Brand new', ru)).toBe('Brand new');
  });

  it('formats a level toast', () => {
    const en = (k: string, v?: Record<string, string | number>) => translate('en', k, v);
    const x = toastTexts({ ...firstBreak, kind: 'level', id: 'level', level: 7, xp: 1234 }, en);
    expect(x.title).toBe('Level 7');
    expect(x.description).toBe('1234 XP in total');
  });
});

describe('in-app toast', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  const show = (p: ProgressToast) =>
    act(() => {
      window.dispatchEvent(new CustomEvent(TOAST_LOCAL_EVENT, { detail: p }));
    });

  it('shows title, description and XP; a click opens Achievements', () => {
    window.location.hash = '#/home';
    render(<I18nProvider><ProgressToasts /></I18nProvider>);
    show(firstBreak);
    expect(screen.getByText('First pause')).toBeInTheDocument();
    expect(screen.getByText('Complete your first break')).toBeInTheDocument();
    expect(screen.getByText('+15 XP')).toBeInTheDocument();
    fireEvent.click(screen.getByText('First pause'));
    expect(window.location.hash).toBe('#/achievements');
    expect(screen.queryByText('First pause')).not.toBeInTheDocument();
  });

  it('closes by itself', () => {
    render(<I18nProvider><ProgressToasts /></I18nProvider>);
    show(firstBreak);
    expect(screen.getByText('First pause')).toBeInTheDocument();
    act(() => {
      vi.advanceTimersByTime(TOAST_MS + 10);
    });
    expect(screen.queryByText('First pause')).not.toBeInTheDocument();
  });
});
