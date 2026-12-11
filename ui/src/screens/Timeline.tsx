import { useState } from 'react';
import { ChevronLeft, ChevronRight } from 'lucide-react';
import { api } from '../api/contracts';
import type { Timeline as TimelineData } from '../api/contracts';
import { Badge, Button, EmptyState, IconButton, PageHeader, ResourceView, Section, Swatch, Table } from '../components';
import { useResource } from '../hooks/useResource';
import { useI18n } from '../i18n';
import { categoryName, safeColor } from '../lib/category';
import { formatClock, formatDate, formatDuration } from '../lib/format';
import { addDays, dayRange, startOfDay } from '../lib/time';
import { STRIP_TICKS } from './charts';
import { AssignButton } from './CategoryAssign';
import type { AssignTarget } from './CategoryAssign';

/** A website session opens the site first; the browser is the alternative. */
function sessionTarget(s: TimelineData['sessions'][number]): AssignTarget {
  const app: AssignTarget = { kind: 'app', key: s.app, categoryId: s.category_id };
  return s.domain ? { kind: 'domain', key: s.domain, categoryId: s.category_id, alt: app } : app;
}

function TimelineBand({ tl }: { tl: TimelineData }) {
  const { t, locale } = useI18n();
  const span = tl.end - tl.start;
  const pos = (a: number, b: number) => ({
    left: `${((Math.max(a, tl.start) - tl.start) / span) * 100}%`,
    width: `${Math.max(0.15, ((Math.min(b, tl.end) - Math.max(a, tl.start)) / span) * 100)}%`,
  });
  return (
    <figure className="band" aria-label={t('timeline.band')}>
      <div className="band-row">
        {tl.away.map((a) => (
          <div key={`a${a.start}`} className="band-seg is-afk" style={pos(a.start, a.end)} title={`${formatClock(a.start, locale)}–${formatClock(a.end, locale)} ${t('kpi.away')}`} />
        ))}
        {tl.sessions.map((s) => (
          <div
            key={`s${s.start}`}
            className="band-seg"
            style={{ ...pos(s.start, s.end), background: safeColor(s.color) }}
            title={`${formatClock(s.start, locale)}–${formatClock(s.end, locale)} ${s.app}`}
          />
        ))}
      </div>
      <div className="daystrip-ticks" aria-hidden="true">
        {STRIP_TICKS.map((tk) => (
          <span key={tk.index} style={{ left: `${(tk.index / 24) * 100}%` }}>{tk.label}</span>
        ))}
      </div>
    </figure>
  );
}

type Row =
  | { kind: 'session'; start: number; end: number; s: TimelineData['sessions'][number] }
  | { kind: 'away'; start: number; end: number; ongoing: boolean };

export function Timeline() {
  const { t, locale } = useI18n();
  const [day, setDay] = useState(() => startOfDay(new Date()));
  const range = dayRange(day);
  const isToday = range.end > Date.now();
  const res = useResource(() => api.getTimeline(range.start, range.end), [range.start], isToday ? 30000 : undefined);

  return (
    <div className="page">
      <PageHeader
        title={t('nav.timeline')}
        subtitle={formatDate(range.start, locale, { weekday: 'long', day: 'numeric', month: 'long' })}
        actions={
          <div className="toolbar">
            <IconButton label={t('action.previous')} icon={<ChevronLeft size={16} />} onClick={() => setDay((d) => addDays(d, -1))} />
            <Button size="sm" disabled={isToday} onClick={() => setDay(startOfDay(new Date()))}>{t('period.today')}</Button>
            <IconButton label={t('action.next')} icon={<ChevronRight size={16} />} disabled={isToday} onClick={() => setDay((d) => addDays(d, 1))} />
          </div>
        }
      />
      <ResourceView resource={res} unavailableText={t('timeline.unavailable')}>
        {(tl) => {
          const rows: Row[] = [
            ...tl.sessions.map((s) => ({ kind: 'session' as const, start: s.start, end: s.end, s })),
            ...tl.away.map((a) => ({ kind: 'away' as const, start: a.start, end: a.end, ongoing: a.ongoing })),
          ].sort((a, b) => b.start - a.start);
          return (
            <>
              <Section
                title={t('timeline.band')}
                actions={
                  <div className="legend">
                    {tl.legend.map((l) => (
                      <span key={String(l.category_id)} className="legend-item">
                        <span className="swatch" style={{ background: safeColor(l.color) }} />
                        {categoryName(l, t)}
                      </span>
                    ))}
                  </div>
                }
              >
                <TimelineBand tl={tl} />
              </Section>
              <Section title={t('timeline.segments')}>
                {rows.length === 0 ? (
                  <EmptyState compact title={t('state.noData.title')}>{t('state.noData.text')}</EmptyState>
                ) : (
                  <Table
                    caption={t('timeline.segments')}
                    rows={rows}
                    rowKey={(r) => `${r.kind}-${r.start}`}
                    dense
                    columns={[
                      { key: 'time', header: t('col.time'), width: '120px', render: (r) => <span className="tabular">{formatClock(r.start, locale)}–{formatClock(r.end, locale)}</span> },
                      {
                        key: 'dur',
                        header: t('col.duration'),
                        width: '96px',
                        align: 'right',
                        render: (r) => formatDuration(r.kind === 'session' ? r.s.active_ms : r.end - r.start, t),
                      },
                      {
                        key: 'app',
                        header: t('col.app'),
                        render: (r) =>
                          r.kind === 'away' ? (
                            <span className="muted">{t('kpi.away')}</span>
                          ) : (
                            <span className="cell-with-badge">
                              <AssignButton target={sessionTarget(r.s)}>{r.s.app}</AssignButton>
                              {r.s.live && <Badge tone="accent">{t('timeline.now')}</Badge>}
                            </span>
                          ),
                      },
                      {
                        key: 'title',
                        header: t('col.title'),
                        render: (r) =>
                          r.kind === 'away' ? (
                            ''
                          ) : r.s.domain ? (
                            <AssignButton target={sessionTarget(r.s)}>{r.s.domain}</AssignButton>
                          ) : (
                            <span className="cell-ellipsis" title={r.s.title ?? ''}>{r.s.title ?? '—'}</span>
                          ),
                      },
                      {
                        key: 'cat',
                        header: t('col.category'),
                        render: (r) => (r.kind === 'away' ? '' : <Swatch color={safeColor(r.s.color)} label={categoryName({ category_id: r.s.category_id, name: r.s.category_name }, t)} />),
                      },
                    ]}
                  />
                )}
              </Section>
            </>
          );
        }}
      </ResourceView>
    </div>
  );
}
