import { CalendarDays, Coffee, Trophy } from 'lucide-react';
import { api } from '../api/contracts';
import { BarCell, DayStrip, EmptyState, PageHeader, ResourceView, Section, Stat, Swatch } from '../components';
import { useBreakState } from '../hooks/useBreakState';
import { useResource } from '../hooks/useResource';
import { useHourly, useUsage } from '../hooks/useUsage';
import { useI18n } from '../i18n';
import { categoryName, safeColor } from '../lib/category';
import { formatClock, formatDate, formatDuration, percent } from '../lib/format';
import { dayRange } from '../lib/time';
import { navigate } from '../shell/router';
import { Button } from '../components';
import { BreakSummary } from './BreakSummary';
import { STRIP_TICKS, stripCells } from './charts';
import { AppsTable, CategoriesTable, DomainsTable } from './UsageTables';
import { AwPortBanner, awBlocked } from './AwPortNotice';
import { MetricsKpis } from './Metrics';
import { useStatus } from '../hooks/useStatus';
import { achievementTitle } from '../lib/achievements';

const REFRESH_MS = 30000;

function BreakSlot() {
  const { t } = useI18n();
  const { res, state } = useBreakState();
  return (
    <Section title={t('home.slot.break')} actions={<Button size="sm" variant="ghost" onClick={() => navigate('breaks')}>{t('action.open')}</Button>}>
      <ResourceView resource={res} compact unavailableText={t('home.slot.break.unavailable')}>
        {() => (state ? <BreakSummary s={state} /> : <EmptyState compact icon={<Coffee size={20} />} title={t('breaks.off')} />)}
      </ResourceView>
    </Section>
  );
}

function ProgressSlot() {
  const { t, locale } = useI18n();
  const profile = useResource(api.getProfile, [], REFRESH_MS);
  const list = useResource(api.getAchievements, [], REFRESH_MS);
  return (
    <Section title={t('home.slot.achievements')} actions={<Button size="sm" variant="ghost" onClick={() => navigate('achievements')}>{t('action.open')}</Button>}>
      <ResourceView resource={profile} compact unavailableText={t('home.slot.achievements.unavailable')}>
        {(p) => (
          <div className="stack-sm">
            <div className="kpi-row kpi-row-2">
              <Stat label={t('achievements.level')} value={String(p.level)} />
              <Stat label={t('achievements.streak')} value={t('unit.days', { n: p.streak })} />
            </div>
            <BarCell value={p.xp_into_level} max={p.xp_into_level + p.xp_to_next} label={t('achievements.xpToNext', { n: p.xp_to_next })} />
            {list.status === 'ready' && (() => {
              const recent = list.data
                .filter((a) => a.unlocked && a.unlocked_at !== null)
                .sort((a, b) => (b.unlocked_at ?? 0) - (a.unlocked_at ?? 0))
                .slice(0, 2);
              return recent.length === 0 ? (
                <EmptyState compact icon={<Trophy size={20} />} title={t('achievements.none')} />
              ) : (
                <ul className="plain-list">
                  {recent.map((a) => (
                    <li key={a.id} className="plain-list-row">
                      <span>{achievementTitle(a.id, a.title, t)}</span>
                      <span className="muted">{formatDate(a.unlocked_at ?? 0, locale)}</span>
                    </li>
                  ))}
                </ul>
              );
            })()}
          </div>
        )}
      </ResourceView>
    </Section>
  );
}

function CalendarSlot() {
  const { t, locale } = useI18n();
  const r = dayRange(new Date());
  const res = useResource(() => api.getCalendarItems(r.start, r.end), [r.start], REFRESH_MS);
  return (
    <Section title={t('home.slot.calendar')} actions={<Button size="sm" variant="ghost" onClick={() => navigate('calendar')}>{t('action.open')}</Button>}>
      <ResourceView resource={res} compact unavailableText={t('calendar.unavailable')}>
        {(items) =>
          items.length === 0 ? (
            <EmptyState compact icon={<CalendarDays size={20} />} title={t('calendar.nothingToday')} />
          ) : (
            <ul className="plain-list">
              {items.slice(0, 5).map((i) => (
                <li key={`${i.kind}-${i.id}-${i.start}`} className="plain-list-row">
                  <Swatch color={safeColor(i.color)} label={<span className="cell-ellipsis">{i.title}</span>} />
                  <span className="muted tabular">{i.all_day ? t('calendar.allDay') : formatClock(i.start, locale)}</span>
                </li>
              ))}
            </ul>
          )
        }
      </ResourceView>
    </Section>
  );
}

export function Home() {
  const { t, locale } = useI18n();
  const today = new Date();
  const range = dayRange(today);
  const usage = useUsage(range, REFRESH_MS);
  const hourly = useHourly(today, REFRESH_MS);
  const aw = useStatus().status.data?.activitywatch;
  const sitesEmpty = awBlocked(aw) ? t('usage.noDomains.awOff', { port: aw!.port }) : undefined;

  return (
    <div className="page">
      <PageHeader title={t('home.title')} subtitle={formatDate(range.start, locale, { weekday: 'long', day: 'numeric', month: 'long' })} />

      <AwPortBanner />

      <ResourceView resource={usage}>
        {(u) => {
          const top = u.by_category[0];
          return (
            <div className="kpi-row">
              <Stat label={t('kpi.active')} value={formatDuration(u.active_ms, t)} />
              <Stat label={t('kpi.away')} value={formatDuration(u.afk_ms, t)} />
              <Stat label={t('kpi.activeShare')} value={`${percent(u.active_ms, u.active_ms + u.afk_ms)}%`} hint={t('kpi.activeShare.hint')} />
              <Stat label={t('kpi.topCategory')} value={top ? categoryName(top, t) : '—'} hint={top ? formatDuration(top.duration_ms, t) : undefined} />
            </div>
          );
        }}
      </ResourceView>

      <MetricsKpis start={range.start} end={range.end} pollMs={REFRESH_MS} />

      <Section title={t('home.dayStrip')}>
        <ResourceView resource={hourly} unavailableText={t('timeline.unavailable')}>
          {(hours) => <DayStrip cells={stripCells(hours, t)} ticks={STRIP_TICKS} label={t('home.dayStrip')} />}
        </ResourceView>
      </Section>

      <div className="grid-2">
        <Section title={t('usage.apps')}>
          <ResourceView resource={usage}>{(u) => <AppsTable rows={u.by_app} total={u.active_ms} limit={8} />}</ResourceView>
        </Section>
        <Section title={t('usage.domains')}>
          <ResourceView resource={usage}>{(u) => <DomainsTable rows={u.by_domain} total={u.active_ms} limit={8} emptyText={sitesEmpty} />}</ResourceView>
        </Section>
      </div>

      <Section title={t('usage.categories')}>
        <ResourceView resource={usage}>{(u) => <CategoriesTable rows={u.by_category} total={u.active_ms} limit={8} />}</ResourceView>
      </Section>

      <div className="grid-3">
        <BreakSlot />
        <ProgressSlot />
        <CalendarSlot />
      </div>
    </div>
  );
}
