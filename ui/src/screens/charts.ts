// Turn period rows into chart inputs.

import type { Bar } from '../components/charts/BarChart';
import type { StripCell } from '../components/charts/DayStrip';
import { categoryName, safeColor } from '../lib/category';
import { formatDuration } from '../lib/format';
import type { PeriodRow } from '../lib/series';
import type { TFunction } from '../i18n';

export function hourLabel(h: number): string {
  return `${String(h).padStart(2, '0')}:00`;
}

export function stripCells(hours: PeriodRow[], t: TFunction): StripCell[] {
  return hours.map((u) => {
    const h = new Date(u.start).getHours();
    const span = Math.max(1, u.end - u.start);
    return {
      color: u.top ? safeColor(u.top.color) : null,
      fill: Math.min(1, u.active_ms / span),
      label: u.top
        ? t('chart.hourCell', { hour: hourLabel(h), category: categoryName(u.top, t), time: formatDuration(u.active_ms, t) })
        : t('chart.hourEmpty', { hour: hourLabel(h) }),
    };
  });
}

export const STRIP_TICKS = [0, 6, 12, 18].map((h) => ({ index: h, label: hourLabel(h) }));

export function activityBars(rows: PeriodRow[], axis: (i: number) => string, full: (i: number) => string, t: TFunction): Bar[] {
  return rows.map((u, i) => ({
    key: String(u.start),
    axis: axis(i),
    label: t('chart.activeAway', { when: full(i), active: formatDuration(u.active_ms, t), away: formatDuration(u.afk_ms, t) }),
    parts: [
      { value: u.active_ms, color: 'var(--accent)' },
      { value: u.afk_ms, color: 'var(--chart-afk)' },
    ],
  }));
}
