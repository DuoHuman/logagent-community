// Productivity, focus, distraction and work/break: KPI tiles and a per-day
// table. Formulas: README, "How metrics are calculated" (db/metrics.rs).

import { api } from '../api/contracts';
import type { FocusMetrics, MetricsPoint } from '../api/contracts';
import { BarCell, EmptyState, ResourceView, Stat, Table } from '../components';
import { useResource } from '../hooks/useResource';
import { useI18n } from '../i18n';
import type { TFunction } from '../i18n';
import { formatDate, formatDuration } from '../lib/format';

const pct = (v: number | null) => (v === null ? '—' : `${Math.round(v)}%`);

export function ratioText(m: FocusMetrics, t: TFunction): string {
  return m.ratio === null ? '—' : t('metrics.ratioValue', { n: m.ratio.toFixed(1) });
}

/** Four KPI tiles for one period. */
export function MetricTiles({ m }: { m: FocusMetrics }) {
  const { t } = useI18n();
  return (
    <div className="kpi-row">
      <Stat
        label={t('metrics.productivity')}
        value={m.productivity_score === null ? '—' : String(Math.round(m.productivity_score))}
        hint={m.uncategorized_pct !== null && m.uncategorized_pct >= 1 ? t('metrics.uncategorizedShare', { n: Math.round(m.uncategorized_pct) }) : t('metrics.productivity.hint')}
      />
      <Stat
        label={t('metrics.focus')}
        value={pct(m.focus_pct)}
        hint={t('metrics.focus.hint', { n: m.focus_blocks, longest: formatDuration(m.longest_focus_ms, t), min: m.focus_min_minutes })}
      />
      <Stat label={t('metrics.distraction')} value={pct(m.distraction_pct)} hint={formatDuration(m.distractive_ms, t)} />
      <Stat
        label={t('metrics.workBreak')}
        value={ratioText(m, t)}
        hint={
          m.minutes_per_break === null
            ? t('metrics.noBreaks')
            : t('metrics.perBreak', { min: Math.round(m.minutes_per_break), breaks: formatDuration(m.break_ms, t) })
        }
      />
    </div>
  );
}

/** Tiles for `[start, end)`, refreshed every `pollMs`. */
export function MetricsKpis({ start, end, pollMs }: { start: number; end: number; pollMs?: number }) {
  const { t } = useI18n();
  const res = useResource(() => api.getFocusMetrics(start, end), [start, end], pollMs);
  return (
    <ResourceView resource={res} compact unavailableText={t('metrics.unavailable')}>
      {(m) => <MetricTiles m={m} />}
    </ResourceView>
  );
}

/** One row per day of `firstDate ..= lastDate` (local YYYY-MM-DD). */
export function MetricsSeriesTable({ firstDate, lastDate }: { firstDate: string; lastDate: string }) {
  const { t, locale } = useI18n();
  const res = useResource(() => api.getMetricsSeries(firstDate, lastDate, 'day'), [firstDate, lastDate]);
  return (
    <ResourceView resource={res} compact unavailableText={t('metrics.unavailable')}>
      {(points: MetricsPoint[]) =>
        points.every((p) => p.active_ms === 0) ? (
          <EmptyState compact title={t('state.noData.title')}>{t('state.noData.text')}</EmptyState>
        ) : (
          <Table
            caption={t('metrics.series')}
            rows={points}
            rowKey={(p) => p.period}
            dense
            columns={[
              { key: 'day', header: t('col.day'), width: '120px', render: (p) => formatDate(p.start, locale, { weekday: 'short', day: 'numeric', month: 'short' }) },
              {
                key: 'prod',
                header: t('metrics.productivity'),
                render: (p) =>
                  p.productivity_score === null ? '—' : <BarCell value={p.productivity_score} max={100} color="var(--label-productive)" label={String(Math.round(p.productivity_score))} />,
              },
              { key: 'focus', header: t('metrics.focus'), width: '90px', align: 'right', render: (p) => pct(p.focus_pct) },
              { key: 'dist', header: t('metrics.distraction'), width: '110px', align: 'right', render: (p) => pct(p.distraction_pct) },
              { key: 'wb', header: t('metrics.workBreak'), width: '120px', align: 'right', render: (p) => ratioText(p, t) },
            ]}
          />
        )
      }
    </ResourceView>
  );
}
