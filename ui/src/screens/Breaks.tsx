import { useState } from 'react';
import { api, BREAK_KINDS } from '../api/contracts';
import type { BreakKind, BreakRecord } from '../api/contracts';
import { getConfig } from '../api/commands';
import { Badge, BarCell, Button, EmptyState, PageHeader, ResourceView, Section, Select, Stat, Table, Toggle } from '../components';
import { useBreakState } from '../hooks/useBreakState';
import { useResource } from '../hooks/useResource';
import { useI18n } from '../i18n';
import { navigate } from '../shell/router';
import { formatClock, formatDuration } from '../lib/format';
import { dayRange } from '../lib/time';
import { BreakSummary, clock } from './BreakSummary';

const OUTCOME_TONE: Record<BreakRecord['outcome'], 'success' | 'warning' | 'neutral'> = {
  completed: 'success',
  finished_early: 'neutral',
  postponed: 'neutral',
  skipped: 'warning',
};

function secsLabel(secs: number, t: (k: string, v?: Record<string, string | number>) => string): string {
  return secs < 60 ? t('unit.sec', { n: secs }) : formatDuration(secs * 1000, t);
}

export function Breaks() {
  const { t, locale } = useI18n();
  const { res, state, run, busy, error } = useBreakState();
  const today = dayRange(new Date());
  const [kind, setKind] = useState<BreakKind>('micro');
  const history = useResource(() => api.getBreakHistory(today.start, today.end), [today.start, state?.current?.started_at ?? 0], 60000);
  const stats = useResource(() => api.getBreakStats(today.start, today.end), [today.start, state?.current?.started_at ?? 0], 60000);
  const config = useResource(getConfig, []);

  return (
    <div className="page">
      <PageHeader title={t('nav.breaks')} subtitle={t('breaks.subtitle')} />
      <ResourceView resource={res} unavailableText={t('breaks.unavailable')}>
        {() =>
          state ? (
            <>
              <div className="grid-2">
                <Section title={t('breaks.now')}>
                  <div className="stack">
                    <BreakSummary s={state} large />
                    <div className="toolbar">
                      {state.current ? (
                        <Button variant="primary" size="sm" disabled={busy} onClick={() => void run(api.finishBreak)}>{t('breaks.finish')}</Button>
                      ) : (
                        <>
                          <Select<BreakKind>
                            aria-label={t('breaks.kind')}
                            value={kind}
                            onChange={setKind}
                            options={BREAK_KINDS.map((k) => ({ value: k, label: t(`breakKind.${k}`) }))}
                          />
                          <Button variant="primary" size="sm" disabled={busy || !state.enabled} onClick={() => void run(() => api.startBreakNow(kind))}>
                            {t('breaks.startNow')}
                          </Button>
                        </>
                      )}
                      {(() => {
                        const left = state.current?.postpones_left ?? state.upcoming?.postpones_left ?? 0;
                        const has = !!(state.current || state.upcoming);
                        return (
                          <>
                            <Button size="sm" disabled={busy || !has || left === 0} onClick={() => void run(api.postponeBreak)}>
                              {left > 0 && has ? t('breaks.postponeLeft', { n: left }) : t('breaks.postpone')}
                            </Button>
                            <Button size="sm" disabled={busy || !has} onClick={() => void run(api.skipBreak)}>{t('breaks.skip')}</Button>
                          </>
                        );
                      })()}
                    </div>
                    <Toggle
                      label={t('breaks.dnd')}
                      description={t('breaks.dnd.hint')}
                      checked={state.dnd.enabled}
                      disabled={busy}
                      onChange={(v) => void run(() => api.setDnd(v, null))}
                    />
                    {error && <p className="form-error" role="alert">{error}</p>}
                  </div>
                </Section>
                <Section title={t('breaks.today')}>
                  <ResourceView resource={stats} compact>
                    {(s) => (
                      <div className="stack">
                        <div className="kpi-row kpi-row-2">
                          <Stat label={t('breaks.compliance')} value={s.compliance === null ? '—' : `${Math.round(s.compliance * 100)}%`} hint={t('breaks.compliance.hint')} />
                          <Stat label={t('breaks.completed')} value={`${s.completed} / ${s.total}`} />
                        </div>
                        <dl className="kv">
                          <dt>{t('outcome.skipped')}</dt>
                          <dd>{s.skipped}</dd>
                          <dt>{t('outcome.finished_early')}</dt>
                          <dd>{s.finished_early}</dd>
                          <dt>{t('breaks.postpones')}</dt>
                          <dd>{s.postpones}</dd>
                        </dl>
                      </div>
                    )}
                  </ResourceView>
                </Section>
              </div>
              <Section title={t('breaks.schedule')} actions={<Button size="sm" variant="ghost" onClick={() => navigate('settings', 'breaks')}>{t('action.settings')}</Button>}>
                <Table
                  caption={t('breaks.schedule')}
                  rows={state.kinds}
                  rowKey={(k) => k.kind}
                  columns={[
                    { key: 'kind', header: t('col.kind'), render: (k) => t(`breakKind.${k.kind}`) },
                    { key: 'every', header: t('breaks.every.col'), render: (k) => formatDuration(k.interval_secs * 1000, t) },
                    { key: 'dur', header: t('col.duration'), render: (k) => secsLabel(k.duration_secs, t) },
                    {
                      key: 'progress',
                      header: t('breaks.untilNext'),
                      width: '40%',
                      render: (k) =>
                        k.enabled ? (
                          <BarCell value={k.active_secs} max={k.interval_secs} label={clock(k.seconds_remaining)} />
                        ) : (
                          <span className="muted">{t('state.off')}</span>
                        ),
                    },
                  ]}
                />
                {config.status === 'ready' && config.data.breaks && (
                  <p className="field-hint">
                    {t('breaks.rules', {
                      warning: secsLabel(config.data.breaks.warning_secs, t),
                      postpone: formatDuration(config.data.breaks.postpone_secs * 1000, t),
                      max: config.data.breaks.max_postpones,
                    })}
                  </p>
                )}
              </Section>
            </>
          ) : (
            <EmptyState title={t('state.loading')} />
          )
        }
      </ResourceView>
      <Section title={t('breaks.history')}>
        <ResourceView resource={history} compact unavailableText={t('breaks.unavailable')}>
          {(rows) => (
            <Table
              caption={t('breaks.history')}
              rows={[...rows].sort((a, b) => b.scheduled_at - a.scheduled_at)}
              rowKey={(r) => r.id}
              empty={<EmptyState compact title={t('breaks.history.empty')} />}
              columns={[
                { key: 'time', header: t('col.time'), width: '90px', render: (r) => <span className="tabular">{formatClock(r.started_at ?? r.scheduled_at, locale)}</span> },
                { key: 'kind', header: t('col.kind'), render: (r) => t(`breakKind.${r.kind}`) },
                {
                  key: 'dur',
                  header: t('col.duration'),
                  align: 'right',
                  render: (r) => (r.started_at !== null ? `${secsLabel(Math.round((r.ended_at - r.started_at) / 1000), t)} / ${secsLabel(r.planned_secs, t)}` : '—'),
                },
                { key: 'post', header: t('breaks.postpones'), width: '110px', align: 'right', render: (r) => r.postpone_count },
                { key: 'outcome', header: t('col.outcome'), width: '180px', render: (r) => <Badge tone={OUTCOME_TONE[r.outcome]}>{t(`outcome.${r.outcome}`)}</Badge> },
              ]}
            />
          )}
        </ResourceView>
      </Section>
    </div>
  );
}
