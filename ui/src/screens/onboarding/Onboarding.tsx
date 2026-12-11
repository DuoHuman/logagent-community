// First-run onboarding: Welcome, Privacy choices, Launch, Ready.
// The "done" flag is `onboarding_completed` in config.json. The older
// localStorage flag is still read once and moved into the config.

import { useEffect, useRef, useState } from 'react';
import { breakSettingsOf, getConfig, getStatus, privacySettingsOf, setAutostart, setOnboardingCompleted, updateBreakSettings, updatePrivacySettings } from '../../api/commands';
import { useConfigWrite } from '../../hooks/useConfigWrite';
import { Button, ResourceView, Toggle } from '../../components';
import { useResource } from '../../hooks/useResource';
import { useI18n } from '../../i18n';
import type { LangPref } from '../../i18n';
import { Select } from '../../components';
import { PREF_ONBOARDED, readPref, writePref } from '../../lib/storage';

/** Whether to show the introduction. Reads the config flag; moves an old
 *  localStorage flag into the config; without a backend (or with one that
 *  has no flag yet) falls back to localStorage. */
export async function needsOnboarding(): Promise<boolean> {
  const local = readPref(PREF_ONBOARDED) === '1';
  try {
    const c = await getConfig();
    if (c.onboarding_completed === undefined) return !local;
    if (c.onboarding_completed) return false;
    if (local) {
      await setOnboardingCompleted(true).catch(() => undefined);
      return false;
    }
    return true;
  } catch {
    return !local;
  }
}

/** Mark the introduction as done (config, and localStorage as a fallback). */
export async function completeOnboarding(): Promise<void> {
  writePref(PREF_ONBOARDED, '1');
  await setOnboardingCompleted(true).catch(() => undefined);
}

const STEPS = ['welcome', 'privacy', 'launch', 'ready'] as const;
type Step = (typeof STEPS)[number];

function Welcome() {
  const { t, pref, setPref } = useI18n();
  return (
    <>
      <p className="prose">{t('onb.welcome.p1')}</p>
      <p className="prose">{t('onb.welcome.p2')}</p>
      <div className="field">
        <label className="field-label" htmlFor="onb-lang">{t('settings.language')}</label>
        <Select<LangPref>
          id="onb-lang"
          value={pref}
          onChange={setPref}
          options={[
            { value: 'system', label: t('settings.followSystem') },
            { value: 'en', label: 'English' },
            { value: 'ru', label: 'Русский' },
          ]}
        />
      </div>
    </>
  );
}

function Privacy() {
  const { t } = useI18n();
  const config = useResource(getConfig, []);
  const write = useConfigWrite(config.reload);
  return (
    <>
      <p className="prose">{t('onb.privacy.p1')}</p>
      <ul className="bullets">
        <li>{t('privacy.never.input')}</li>
        <li>{t('privacy.never.media')}</li>
        <li>{t('privacy.never.network')}</li>
      </ul>
      <ResourceView resource={config} compact>
        {(c) => (
          <>
            <Toggle label={t('privacy.titles')} description={t('privacy.titles.hint')} checked={c.privacy.record_window_titles} disabled={write.busy} onChange={(v) => void write.run(() => updatePrivacySettings({ ...privacySettingsOf(c), record_window_titles: v }))} />
            <Toggle label={t('privacy.urls')} description={t('privacy.urls.hint')} checked={c.privacy.record_urls} disabled={write.busy} onChange={(v) => void write.run(() => updatePrivacySettings({ ...privacySettingsOf(c), record_urls: v }))} />
            <p className="field-hint">{t('onb.privacy.later')}</p>
            {write.error && <p className="form-error" role="alert">{t('settings.saveFailed', { error: write.error })}</p>}
          </>
        )}
      </ResourceView>
    </>
  );
}

function Launch() {
  const { t } = useI18n();
  const status = useResource(getStatus, []);
  const config = useResource(getConfig, []);
  const [busy, setBusy] = useState(false);
  const write = useConfigWrite(config.reload);
  const noop = () => undefined;
  return (
    <>
      <p className="prose">{t('onb.launch.p1')}</p>
      <ResourceView resource={status} compact>
        {(s) => (
          <Toggle
            label={t('settings.autostart')}
            description={t('settings.autostart.hint')}
            checked={s.autostart}
            disabled={busy}
            onChange={async (v) => {
              setBusy(true);
              try {
                await setAutostart(v);
              } catch {
                /* shown by the unchanged switch */
              } finally {
                setBusy(false);
                status.reload();
              }
            }}
          />
        )}
      </ResourceView>
      {config.data?.breaks ? (
        <Toggle
          label={t('settings.breaks.enabled')}
          description={t('onb.launch.breaksConfig')}
          checked={config.data.breaks.enabled}
          disabled={write.busy}
          onChange={(v) => {
            const s = config.data && breakSettingsOf(config.data);
            if (s) void write.run(() => updateBreakSettings({ ...s, enabled: v }));
          }}
        />
      ) : (
        <Toggle label={t('settings.breaks.enabled')} description={t('onb.launch.breaksLater')} checked={false} disabled onChange={noop} />
      )}
    </>
  );
}

function Ready() {
  const { t } = useI18n();
  return (
    <>
      <p className="prose">{t('onb.ready.p1')}</p>
      <p className="prose">{t('onb.ready.p2')}</p>
    </>
  );
}

const BODIES: Record<Step, () => JSX.Element> = { welcome: Welcome, privacy: Privacy, launch: Launch, ready: Ready };

export function Onboarding({ onDone }: { onDone: () => void }) {
  const { t } = useI18n();
  const [i, setI] = useState(0);
  const step = STEPS[i];
  const Body = BODIES[step];
  const headRef = useRef<HTMLHeadingElement>(null);

  useEffect(() => {
    headRef.current?.focus();
  }, [i]);

  const finish = () => {
    void completeOnboarding();
    onDone();
  };

  return (
    <div className="onb" role="dialog" aria-modal="true" aria-labelledby="onb-title">
      <div className="onb-box">
        <ol className="onb-steps" aria-label={t('onb.progress', { n: i + 1, total: STEPS.length })}>
          {STEPS.map((s, k) => (
            <li key={s} className={k === i ? 'is-current' : k < i ? 'is-done' : ''} aria-current={k === i ? 'step' : undefined}>
              <span className="onb-step-num">{k + 1}</span>
              <span className="onb-step-label">{t(`onb.step.${s}`)}</span>
            </li>
          ))}
        </ol>
        <h1 id="onb-title" className="onb-title" tabIndex={-1} ref={headRef}>{t(`onb.${step}.title`)}</h1>
        <div className="onb-body">
          <Body />
        </div>
        <div className="onb-foot">
          {i > 0 ? <Button onClick={() => setI(i - 1)}>{t('action.back')}</Button> : <Button variant="ghost" onClick={finish}>{t('onb.skip')}</Button>}
          {i < STEPS.length - 1 ? (
            <Button variant="primary" onClick={() => setI(i + 1)}>{t('action.next')}</Button>
          ) : (
            <Button variant="primary" onClick={finish}>{t('onb.start')}</Button>
          )}
        </div>
      </div>
    </div>
  );
}
