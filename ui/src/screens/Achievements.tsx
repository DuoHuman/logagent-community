import { api } from '../api/contracts';
import { Badge, BarCell, EmptyState, PageHeader, ResourceView, Section, Stat, Table } from '../components';
import { useResource } from '../hooks/useResource';
import { useI18n } from '../i18n';
import { formatDate } from '../lib/format';
import { addDays, startOfDay } from '../lib/time';
import { achievementDescription, achievementTitle } from '../lib/achievements';

export function Achievements() {
  const { t, locale } = useI18n();
  const profile = useResource(api.getProfile, [], 60000);
  const list = useResource(api.getAchievements, [], 60000);
  const since = addDays(startOfDay(new Date()), -13).getTime();
  const xp = useResource(() => api.getXpHistory(since, Date.now()), [since]);

  return (
    <div className="page">
      <PageHeader title={t('nav.achievements')} subtitle={t('achievements.subtitle')} />
      <ResourceView resource={profile} unavailableText={t('achievements.unavailable')}>
        {(p) => (
          <>
            <div className="kpi-row">
              <Stat label={t('achievements.level')} value={String(p.level)} hint={t('achievements.xpTotal', { n: p.xp })} />
              <Stat
                label={t('achievements.streak')}
                value={t('unit.days', { n: p.streak })}
                hint={p.today_counts ? t('achievements.todayCounts') : t('achievements.todayNeeds', { n: Math.max(0, p.streak_min_active_minutes - p.today_active_minutes) })}
              />
              <Stat label={t('achievements.best')} value={t('unit.days', { n: p.best_streak })} />
              <Stat label={t('achievements.freezes')} value={`${p.freezes} / ${p.max_freezes}`} hint={t('achievements.freezes.hint')} />
            </div>
            <Section title={t('achievements.levelProgress', { n: p.level + 1 })}>
              <BarCell value={p.xp_into_level} max={p.xp_into_level + p.xp_to_next} label={t('achievements.xpToNext', { n: p.xp_to_next })} />
            </Section>
          </>
        )}
      </ResourceView>
      <Section title={t('achievements.list')}>
        <ResourceView resource={list} unavailableText={t('achievements.unavailable')}>
          {(rows) => (
            <Table
              caption={t('achievements.list')}
              rows={[...rows].sort((a, b) => Number(b.unlocked) - Number(a.unlocked) || b.progress / b.target - a.progress / a.target)}
              rowKey={(a) => a.id}
              columns={[
                { key: 'name', header: t('col.name'), render: (a) => <strong className="fw-medium">{achievementTitle(a.id, a.title, t)}</strong> },
                { key: 'desc', header: t('col.description'), render: (a) => <span className="muted">{achievementDescription(a.id, a.description, t)}</span> },
                { key: 'xp', header: 'XP', width: '64px', align: 'right', render: (a) => a.xp },
                {
                  key: 'progress',
                  header: t('col.progress'),
                  width: '180px',
                  render: (a) => <BarCell value={a.progress} max={a.target} label={`${a.progress} / ${a.target}`} />,
                },
                {
                  key: 'state',
                  header: t('col.state'),
                  width: '140px',
                  render: (a) =>
                    a.unlocked ? <Badge tone="success">{a.unlocked_at ? formatDate(a.unlocked_at, locale) : t('achievements.unlocked')}</Badge> : <Badge>{t('achievements.locked')}</Badge>,
                },
              ]}
            />
          )}
        </ResourceView>
      </Section>
      <Section title={t('achievements.xpHistory')}>
        <ResourceView resource={xp} compact>
          {(rows) => (
            <Table
              caption={t('achievements.xpHistory')}
              rows={[...rows].sort((a, b) => b.at - a.at).slice(0, 30)}
              rowKey={(e, i) => `${e.source}-${e.ref}-${i}`}
              dense
              empty={<EmptyState compact title={t('achievements.xpHistory.empty')} />}
              columns={[
                { key: 'when', header: t('col.time'), width: '150px', render: (e) => formatDate(e.at, locale, { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' }) },
                { key: 'src', header: t('col.source'), render: (e) => t(`xpSource.${e.source}`) },
                { key: 'amount', header: 'XP', width: '80px', align: 'right', render: (e) => `+${e.amount}` },
              ]}
            />
          )}
        </ResourceView>
      </Section>
    </div>
  );
}
