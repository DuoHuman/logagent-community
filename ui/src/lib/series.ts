// Adapters from backend series to chart rows.

import type { LegendEntry, Timeline, UsagePoint } from '../api/contracts';

export interface PeriodRow {
  start: number;
  end: number;
  active_ms: number;
  afk_ms: number;
  /** Category with the most time in the period, if any. */
  top: LegendEntry | null;
}

function clip(a: number, b: number, start: number, end: number): number {
  return Math.max(0, Math.min(b, end) - Math.max(a, start));
}

/** One row per local hour of a timeline (get_timeline `hours` + `away`). */
export function hourRows(tl: Timeline): PeriodRow[] {
  const legend = new Map(tl.legend.map((l) => [l.category_id, l]));
  return tl.hours.map((h) => {
    const end = new Date(h.start);
    end.setHours(end.getHours() + 1);
    const e = end.getTime();
    const afk = tl.away.reduce((sum, a) => sum + clip(a.start, a.end, h.start, e), 0);
    const first = h.by_category[0];
    return {
      start: h.start,
      end: e,
      active_ms: h.active_ms,
      afk_ms: afk,
      top: first && first.ms > 0 ? legend.get(first.category_id) ?? null : null,
    };
  });
}

/** One row per usage-series point (get_usage_series). */
export function pointRows(points: UsagePoint[]): PeriodRow[] {
  return points.map((p) => ({ start: p.start, end: p.end, active_ms: p.active_ms, afk_ms: p.afk_ms, top: null }));
}

export interface SplitTotals {
  productive_ms: number;
  neutral_ms: number;
  distractive_ms: number;
  uncategorized_ms: number;
}

export function sumSplit(points: SplitTotals[]): SplitTotals {
  return points.reduce(
    (s, p) => ({
      productive_ms: s.productive_ms + p.productive_ms,
      neutral_ms: s.neutral_ms + p.neutral_ms,
      distractive_ms: s.distractive_ms + p.distractive_ms,
      uncategorized_ms: s.uncategorized_ms + p.uncategorized_ms,
    }),
    { productive_ms: 0, neutral_ms: 0, distractive_ms: 0, uncategorized_ms: 0 },
  );
}
