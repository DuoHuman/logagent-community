import type { TFunction } from '../i18n';

/**
 * Duration for people: "0 min", "45 min", "2 h 05 min", "3 h".
 * Rounded to whole minutes; negative values count as zero.
 */
export function formatDuration(ms: number, t: TFunction): string {
  const totalMin = Math.max(0, Math.round(ms / 60000));
  const h = Math.floor(totalMin / 60);
  const m = totalMin % 60;
  if (h === 0) return t('unit.min', { n: m });
  if (m === 0) return t('unit.h', { n: h });
  return `${t('unit.h', { n: h })} ${t('unit.min', { n: String(m).padStart(2, '0') })}`;
}

/** Share of a total as a whole percent, 0 when the total is 0. */
export function percent(part: number, total: number): number {
  if (total <= 0) return 0;
  return Math.round((part / total) * 100);
}

export function formatClock(ts: number, locale: string): string {
  return new Date(ts).toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' });
}

export function formatDate(ts: number, locale: string, opts?: Intl.DateTimeFormatOptions): string {
  return new Date(ts).toLocaleDateString(locale, opts ?? { day: 'numeric', month: 'long' });
}
