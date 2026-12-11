// The review of one day: totals, split, top categories, breaks, calendar
// items and the closing note. Used by the Calendar screen.

import { useEffect, useState } from 'react';
import { Trash2 } from 'lucide-react';
import { api } from '../api/contracts';
import type { DayReview } from '../api/contracts';
import { BarCell, Button, EmptyState, IconButton, ResourceView, Section, Stat, Swatch } from '../components';
import { useResource } from '../hooks/useResource';
import { useI18n } from '../i18n';
import { categoryName, safeColor } from '../lib/category';
import { formatClock, formatDate, formatDuration, percent } from '../lib/format';
import { MetricsKpis } from './Metrics';

const LABELS = ['productive', 'neutral', 'distractive', 'uncategorized'] as const;

function NoteEditor({ review, onSaved }: { review: DayReview; onSaved: () => void }) {
  const { t, locale } = useI18n();
  const [text, setText] = useState(review.note?.note ?? '');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => setText(review.note?.note ?? ''), [review.date, review.note?.note]);

  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      await api.closeDay(review.date, text);
      onSaved();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="field">
      <label className="field-label" htmlFor={`note-${review.date}`}>{t('review.note')}</label>
      <textarea id={`note-${review.date}`} className="textarea" rows={3} value={text} onChange={(e) => setText(e.target.value)} maxLength={2000} />
      <div className="toolbar">
        <Button size="sm" variant="primary" disabled={busy} onClick={() => void save()}>
          {review.note?.closed_at ? t('review.saveNote') : t('review.closeDay')}
        </Button>
        {review.note?.closed_at && <span className="field-hint">{t('review.closedAt', { time: formatClock(review.note.closed_at, locale) })}</span>}
      </div>
      {error && <p className="form-error" role="alert">{error}</p>}
    </div>
  );
}

export function DayReviewPanel({ date, onCalendarChanged }: { date: string; onCalendarChanged: () => void }) {
  const { t, locale } = useI18n();
  const res = useResource(() => api.getDayReview(date), [date]);
  const [y, m, d] = date.split('-').map(Number);

  const removeBlock = async (id: number) => {
    if (!window.confirm(t('calendar.deleteBlockConfirm'))) return;
    try {
      await api.deletePlannedBlock(id);
    } finally {
      res.reload();
      onCalendarChanged();
    }
  };

  return (
    <Section title={formatDate(new Date(y, m - 1, d).getTime(), locale, { weekday: 'long', day: 'numeric', month: 'long' })}>
      <ResourceView resource={res} compact unavailableText={t('calendar.review.unavailable')}>
        {(r) => {
          const splitTotal = LABELS.reduce((n, l) => n + r.split[`${l}_ms`], 0);
          return (
            <div className="stack">
              <div className="kpi-row kpi-row-2">
                <Stat label={t('kpi.active')} value={formatDuration(r.active_ms, t)} />
                <Stat label={t('kpi.away')} value={formatDuration(r.afk_ms, t)} />
              </div>
              <div className="kpi-compact">
                <MetricsKpis start={r.start} end={r.end} />
              </div>
              {r.first_activity !== null && (
                <dl className="kv">
                  <dt>{t('review.first')}</dt>
                  <dd>{formatClock(r.first_activity, locale)}</dd>
                  <dt>{t('review.last')}</dt>
                  <dd>{r.last_activity !== null ? formatClock(r.last_activity, locale) : '—'}</dd>
                  <dt>{t('review.breaks')}</dt>
                  <dd>
                    {r.breaks && r.breaks.total > 0
                      ? t('review.breaksValue', { done: r.breaks.completed, total: r.breaks.total })
                      : '—'}
                  </dd>
                </dl>
              )}
              {splitTotal > 0 && (
                <div className="stack-sm">
                  {LABELS.map((l) => (
                    <div key={l} className="split-row">
                      <span className="split-label">{t(`label.${l}`)}</span>
                      <BarCell value={r.split[`${l}_ms`]} max={splitTotal} color={`var(--label-${l})`} label={`${percent(r.split[`${l}_ms`], splitTotal)}%`} />
                    </div>
                  ))}
                </div>
              )}
              {r.top_categories.length > 0 && (
                <ul className="plain-list">
                  {r.top_categories.map((c) => (
                    <li key={String(c.category_id)} className="plain-list-row">
                      <Swatch color={safeColor(c.color)} label={categoryName(c, t)} />
                      <span className="muted">{formatDuration(c.duration_ms, t)}</span>
                    </li>
                  ))}
                </ul>
              )}
              <div>
                <h3 className="sub-title">{t('calendar.items')}</h3>
                {r.calendar.length === 0 ? (
                  <EmptyState compact title={t('calendar.nothingThisDay')} />
                ) : (
                  <ul className="plain-list">
                    {r.calendar.map((i) => (
                      <li key={`${i.kind}-${i.id}-${i.start}`} className="plain-list-row">
                        <Swatch color={safeColor(i.color)} label={<span className="cell-ellipsis">{i.title}</span>} />
                        <span className="row-actions">
                          <span className="muted tabular">
                            {i.all_day ? t('calendar.allDay') : `${formatClock(i.start, locale)}–${formatClock(i.end, locale)}`}
                          </span>
                          {i.kind === 'planned' && (
                            <IconButton label={t('calendar.deleteBlock', { title: i.title })} icon={<Trash2 size={14} />} onClick={() => void removeBlock(i.id)} />
                          )}
                        </span>
                      </li>
                    ))}
                  </ul>
                )}
              </div>
              <NoteEditor review={r} onSaved={res.reload} />
            </div>
          );
        }}
      </ResourceView>
    </Section>
  );
}
