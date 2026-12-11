import { useState } from 'react';
import { ChevronLeft, ChevronRight } from 'lucide-react';
import { BarChart, Button, IconButton, PageHeader, ResourceView, Section, Segmented, Stat } from '../components';
import { useHourly, useUsage, useWeekly } from '../hooks/useUsage';
import { useResource } from '../hooks/useResource';
import { api } from '../api/contracts';
import { sumSplit } from '../lib/series';
import { BarCell, Table } from '../components';
import { useI18n } from '../i18n';
import { formatDate, formatDuration, percent } from '../lib/format';
import { addDays, dayRange, isoDate, startOfDay, weekRange } from '../lib/time';
import { activityBars, hourLabel } from './charts';
import { AppsTable, CategoriesTable, DomainsTable } from './UsageTables';
import { AwPortBanner } from './AwPortNotice';
import { MetricsKpis, MetricsSeriesTable } from './Metrics';

type Period = 'day' | 'week';

function HourlyChart({ day }: { day: Date }) {
  const { t } = useI18n();
  const res = useHourly(day);
  return (
    <ResourceView resource={res}>
      {(hours) => (
        <BarChart
          label={t('analytics.chart.hourly')}
          bars={activityBars(hours, (h) => (h % 3 === 0 ? String(h).padStart(2, '0') : ''), (h) => hourLabel(h), t)}
        />
      )}
    </ResourceView>
  );
}

function WeeklyChart({ day }: { day: Date }) {
  const { t, locale } = useI18n();
  const res = useWeekly(day);
  return (
    <ResourceView resource={res}>
      {(days) => (
        <BarChart
          label={t('analytics.chart.weekly')}
          bars={activityBars(
            days,
            (i) => formatDate(days[i].start, locale, { weekday: 'short' }),
            (i) => formatDate(days[i].start, locale, { weekday: 'long', day: 'numeric', month: 'long' }),
            t,
          )}
        />
      )}
    </ResourceView>
  );
}

const LABELS = ['productive', 'neutral', 'distractive', 'uncategorized'] as const;

function SplitTable({ first, last }: { first: Date; last: Date }) {
  const { t } = useI18n();
  const res = useResource(() => api.getUsageSeries(isoDate(first), isoDate(last), 'day'), [first.getTime(), last.getTime()]);
  return (
    <ResourceView resource={res} compact unavailableText={t('state.unavailable.text')}>
      {(points) => {
        const s = sumSplit(points);
        const total = LABELS.reduce((n, l) => n + s[`${l}_ms`], 0);
        return (
          <Table
            caption={t('analytics.byType')}
            rows={[...LABELS]}
            rowKey={(l) => l}
            columns={[
              { key: 'type', header: t('col.label'), render: (l) => t(`label.${l}`) },
              {
                key: 'time',
                header: t('col.time'),
                width: '45%',
                render: (l) => <BarCell value={s[`${l}_ms`]} max={total} color={`var(--label-${l})`} label={formatDuration(s[`${l}_ms`], t)} />,
              },
              { key: 'share', header: t('col.share'), width: '64px', align: 'right', render: (l) => `${percent(s[`${l}_ms`], total)}%` },
            ]}
          />
        );
      }}
    </ResourceView>
  );
}

export function Analytics() {
  const { t, locale } = useI18n();
  const [period, setPeriod] = useState<Period>('day');
  const [anchor, setAnchor] = useState(() => startOfDay(new Date()));
  const range = period === 'day' ? dayRange(anchor) : weekRange(anchor);
  const usage = useUsage(range);
  const step = period === 'day' ? 1 : 7;
  const isCurrent = range.end > Date.now();

  const title =
    period === 'day'
      ? formatDate(range.start, locale, { weekday: 'long', day: 'numeric', month: 'long' })
      : `${formatDate(range.start, locale)} – ${formatDate(addDays(new Date(range.end), -1).getTime(), locale)}`;

  return (
    <div className="page">
      <PageHeader
        title={t('analytics.title')}
        subtitle={title}
        actions={
          <div className="toolbar">
            <Segmented
              label={t('analytics.period')}
              value={period}
              onChange={setPeriod}
              items={[
                { key: 'day', label: t('period.day') },
                { key: 'week', label: t('period.week') },
              ]}
            />
            <IconButton label={t('action.previous')} icon={<ChevronLeft size={16} />} onClick={() => setAnchor((d) => addDays(d, -step))} />
            <Button size="sm" disabled={isCurrent} onClick={() => setAnchor(startOfDay(new Date()))}>
              {period === 'day' ? t('period.today') : t('period.thisWeek')}
            </Button>
            <IconButton label={t('action.next')} icon={<ChevronRight size={16} />} disabled={isCurrent} onClick={() => setAnchor((d) => addDays(d, step))} />
          </div>
        }
      />

      <ResourceView resource={usage}>
        {(u) => (
          <div className="kpi-row">
            <Stat label={t('kpi.active')} value={formatDuration(u.active_ms, t)} />
            <Stat label={t('kpi.away')} value={formatDuration(u.afk_ms, t)} />
            <Stat label={t('kpi.activeShare')} value={`${percent(u.active_ms, u.active_ms + u.afk_ms)}%`} hint={t('kpi.activeShare.hint')} />
            <Stat label={t('kpi.apps')} value={String(u.by_app.length)} />
          </div>
        )}
      </ResourceView>

      <Section
        title={period === 'day' ? t('analytics.chart.hourly') : t('analytics.chart.weekly')}
        actions={
          <div className="legend">
            <span className="legend-item"><span className="swatch" style={{ background: 'var(--accent)' }} />{t('kpi.active')}</span>
            <span className="legend-item"><span className="swatch" style={{ background: 'var(--chart-afk)' }} />{t('kpi.away')}</span>
          </div>
        }
      >
        {period === 'day' ? <HourlyChart day={anchor} /> : <WeeklyChart day={anchor} />}
      </Section>

      <Section title={t('metrics.title')} actions={<span className="field-hint">{t('metrics.howHint')}</span>}>
        <div className="stack">
          <MetricsKpis start={range.start} end={range.end} />
          <MetricsSeriesTable firstDate={isoDate(new Date(weekRange(anchor).start))} lastDate={isoDate(addDays(new Date(weekRange(anchor).end), -1))} />
        </div>
      </Section>

      <Section title={t('analytics.byType')}>
        <SplitTable first={new Date(range.start)} last={addDays(new Date(range.end), -1)} />
      </Section>

      <div className="grid-2">
        <Section title={t('usage.categories')}>
          <ResourceView resource={usage}>{(u) => <CategoriesTable rows={u.by_category} total={u.active_ms} />}</ResourceView>
        </Section>
        <Section title={t('usage.apps')}>
          <ResourceView resource={usage}>{(u) => <AppsTable rows={u.by_app} total={u.active_ms} limit={15} />}</ResourceView>
        </Section>
      </div>
      <Section title={t('usage.domains')}>
        <AwPortBanner />
        <ResourceView resource={usage}>{(u) => <DomainsTable rows={u.by_domain} total={u.active_ms} limit={15} />}</ResourceView>
      </Section>
    </div>
  );
}
