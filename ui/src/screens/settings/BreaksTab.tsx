import { useEffect, useState } from 'react';
import { breakSettingsOf, getConfig, updateBreakSettings } from '../../api/commands';
import { api, BREAK_KINDS } from '../../api/contracts';
import type { BreakKind } from '../../api/contracts';
import type { BreakSettings } from '../../api/types';
import { LIMITS } from '../../api/types';
import { Button, EmptyState, Field, Input, ResourceView, Section, Table, Toggle } from '../../components';
import { useBreakState } from '../../hooks/useBreakState';
import { useConfigWrite } from '../../hooks/useConfigWrite';
import { useResource } from '../../hooks/useResource';
import { useT } from '../../i18n';
import type { TFunction } from '../../i18n';
import { BreakFullscreenSettings } from './BreakFullscreenSettings';

/** A number input for a value stored in seconds, shown in `unit` seconds
 *  (1 = seconds, 60 = minutes). An empty field is NaN until filled. */
export function UnitInput({ id, secs, unit, min, max, label, onChange, disabled }: {
  id?: string;
  secs: number;
  unit: 1 | 60;
  min: number;
  max: number;
  label?: string;
  onChange: (secs: number) => void;
  disabled?: boolean;
}) {
  const t = useT();
  return (
    <span className="input-unit">
      <Input
        id={id}
        type="number"
        className="input-num"
        aria-label={label}
        min={Math.ceil(min / unit)}
        max={Math.floor(max / unit)}
        step={1}
        value={Number.isFinite(secs) ? Math.round(secs / unit) : ''}
        disabled={disabled}
        onChange={(e) => onChange(e.target.value === '' ? NaN : Math.round(Number(e.target.value) * unit))}
      />
      <span className="muted">{unit === 60 ? t('unit.minShort') : t('unit.secShort')}</span>
    </span>
  );
}

/** Micro breaks are set in seconds, the others in minutes. */
const durationUnit = (k: BreakKind): 1 | 60 => (k === 'micro' ? 1 : 60);

/** A message for the first value the backend would refuse, or null. */
export function checkBreakSettings(s: BreakSettings, t: TFunction): string | null {
  const bad = (v: number, [lo, hi]: readonly [number, number]) => !Number.isFinite(v) || v < lo || v > hi;
  for (const k of BREAK_KINDS) {
    const kind = t(`breakKind.${k}`);
    if (bad(s[k].interval_secs, LIMITS.intervalSecs)) return t('settings.breaks.err.interval', { kind });
    if (bad(s[k].duration_secs, LIMITS.durationSecs)) return t('settings.breaks.err.duration', { kind });
    if (s[k].duration_secs >= s[k].interval_secs) return t('settings.breaks.err.longer', { kind });
  }
  if (bad(s.warning_secs, LIMITS.warningSecs)) return t('settings.breaks.err.warning');
  if (bad(s.postpone_secs, LIMITS.postponeSecs)) return t('settings.breaks.err.postpone');
  if (bad(s.max_postpones, LIMITS.maxPostpones)) return t('settings.breaks.err.maxPostpones');
  return null;
}

export function BreaksTab() {
  const t = useT();
  const config = useResource(getConfig, []);
  const { state, run, busy, error } = useBreakState();
  const write = useConfigWrite(config.reload);
  const [draft, setDraft] = useState<BreakSettings | null>(null);
  const saved = config.data ? breakSettingsOf(config.data) : null;

  useEffect(() => {
    if (saved && draft === null) setDraft(saved);
  }, [saved, draft]);

  const dirty = draft !== null && saved !== null && JSON.stringify(draft) !== JSON.stringify(saved);
  const invalid = draft ? checkBreakSettings(draft, t) : null;
  const setKind = (k: BreakKind, patch: Partial<BreakSettings[BreakKind]>) =>
    setDraft((d) => (d ? { ...d, [k]: { ...d[k], ...patch } } : d));
  const save = async () => {
    if (!draft || invalid) return;
    const c = await write.run(() => updateBreakSettings(draft));
    if (c) setDraft(breakSettingsOf(c));
  };

  return (
    <>
      <Section title={t('breaks.dnd')}>
        {state ? (
          <>
            <Toggle label={t('breaks.dnd')} description={t('breaks.dnd.hint')} checked={state.dnd.enabled} disabled={busy} onChange={(v) => void run(() => api.setDnd(v, null))} />
            {error && <p className="form-error" role="alert">{error}</p>}
          </>
        ) : (
          <p className="muted">{t('breaks.unavailable')}</p>
        )}
      </Section>
      <Section title={t('settings.breaks.fullscreenBreak')}>
        <BreakFullscreenSettings />
      </Section>
      <Section title={t('settings.tab.breaks')}>
        <ResourceView resource={config} compact>
          {() =>
            !draft ? (
              <EmptyState compact title={t('state.unavailable.title')}>{t('breaks.unavailable')}</EmptyState>
            ) : (
              <>
                <Toggle label={t('settings.breaks.enabled')} checked={draft.enabled} disabled={write.busy} onChange={(v) => setDraft({ ...draft, enabled: v })} />
                <Table
                  caption={t('breaks.schedule')}
                  rows={BREAK_KINDS.map((k) => ({ kind: k, ...draft[k] }))}
                  rowKey={(r) => r.kind}
                  dense
                  columns={[
                    { key: 'kind', header: t('col.kind'), render: (r) => t(`breakKind.${r.kind}`) },
                    {
                      key: 'on',
                      header: t('col.state'),
                      render: (r) => (
                        <input
                          type="checkbox"
                          role="switch"
                          className="toggle"
                          aria-label={t('settings.breaks.kindOn', { kind: t(`breakKind.${r.kind}`) })}
                          checked={r.enabled}
                          disabled={write.busy}
                          onChange={(e) => setKind(r.kind, { enabled: e.target.checked })}
                        />
                      ),
                    },
                    {
                      key: 'every',
                      header: t('breaks.every.col'),
                      render: (r) => (
                        <UnitInput
                          secs={r.interval_secs}
                          unit={60}
                          min={LIMITS.intervalSecs[0]}
                          max={LIMITS.intervalSecs[1]}
                          label={t('settings.breaks.intervalOf', { kind: t(`breakKind.${r.kind}`) })}
                          disabled={write.busy}
                          onChange={(v) => setKind(r.kind, { interval_secs: v })}
                        />
                      ),
                    },
                    {
                      key: 'dur',
                      header: t('col.duration'),
                      render: (r) => (
                        <UnitInput
                          secs={r.duration_secs}
                          unit={durationUnit(r.kind)}
                          min={LIMITS.durationSecs[0]}
                          max={LIMITS.durationSecs[1]}
                          label={t('settings.breaks.durationOf', { kind: t(`breakKind.${r.kind}`) })}
                          disabled={write.busy}
                          onChange={(v) => setKind(r.kind, { duration_secs: v })}
                        />
                      ),
                    },
                  ]}
                />
                <div className="form kv-spaced">
                  <Field label={t('settings.breaks.warning')} hint={t('settings.breaks.warning.hint')}>
                    {(id) => <UnitInput id={id} secs={draft.warning_secs} unit={1} min={LIMITS.warningSecs[0]} max={LIMITS.warningSecs[1]} disabled={write.busy} onChange={(v) => setDraft({ ...draft, warning_secs: v })} />}
                  </Field>
                  <Field label={t('settings.breaks.postpone')}>
                    {(id) => <UnitInput id={id} secs={draft.postpone_secs} unit={60} min={LIMITS.postponeSecs[0]} max={LIMITS.postponeSecs[1]} disabled={write.busy} onChange={(v) => setDraft({ ...draft, postpone_secs: v })} />}
                  </Field>
                  <Field label={t('settings.breaks.maxPostpones')}>
                    {(id) => (
                      <Input
                        id={id}
                        type="number"
                        className="input-num"
                        min={LIMITS.maxPostpones[0]}
                        max={LIMITS.maxPostpones[1]}
                        step={1}
                        value={Number.isFinite(draft.max_postpones) ? draft.max_postpones : ''}
                        disabled={write.busy}
                        onChange={(e) => setDraft({ ...draft, max_postpones: e.target.value === '' ? NaN : Math.round(Number(e.target.value)) })}
                      />
                    )}
                  </Field>
                </div>
                <Toggle label={t('settings.breaks.fullscreen')} description={t('settings.breaks.fullscreen.hint')} checked={draft.quiet_in_fullscreen} disabled={write.busy} onChange={(v) => setDraft({ ...draft, quiet_in_fullscreen: v })} />
                {(invalid ?? write.error) && <p className="form-error" role="alert">{invalid ?? t('settings.saveFailed', { error: write.error ?? '' })}</p>}
                <div className="form-actions">
                  <Button variant="primary" disabled={!dirty || !!invalid || write.busy} onClick={() => void save()}>{t('action.save')}</Button>
                  <Button disabled={!dirty || write.busy} onClick={() => setDraft(saved)}>{t('action.reset')}</Button>
                </div>
              </>
            )
          }
        </ResourceView>
      </Section>
    </>
  );
}
