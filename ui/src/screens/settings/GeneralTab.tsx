import { useState } from 'react';
import { getStatus, setAutostart } from '../../api/commands';
import { Field, ResourceView, Section, Select, Toggle } from '../../components';
import { useResource } from '../../hooks/useResource';
import { useI18n } from '../../i18n';
import type { LangPref } from '../../i18n';
import { useTheme } from '../../theme/theme';
import type { ThemePref } from '../../theme/theme';

export function GeneralTab() {
  const { t, pref: langPref, setPref: setLang } = useI18n();
  const { pref: themePref, setPref: setTheme } = useTheme();
  const status = useResource(getStatus, []);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const onAutostart = async (enabled: boolean) => {
    setSaving(true);
    setError(null);
    try {
      await setAutostart(enabled);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
      status.reload();
    }
  };

  return (
    <>
      <Section title={t('settings.appearance')}>
        <div className="form">
          <Field label={t('settings.language')}>
            {(id) => (
              <Select<LangPref>
                id={id}
                value={langPref}
                onChange={setLang}
                options={[
                  { value: 'system', label: t('settings.followSystem') },
                  { value: 'en', label: 'English' },
                  { value: 'ru', label: 'Русский' },
                ]}
              />
            )}
          </Field>
          <Field label={t('settings.theme')}>
            {(id) => (
              <Select<ThemePref>
                id={id}
                value={themePref}
                onChange={setTheme}
                options={[
                  { value: 'system', label: t('settings.followSystem') },
                  { value: 'light', label: t('settings.theme.light') },
                  { value: 'dark', label: t('settings.theme.dark') },
                ]}
              />
            )}
          </Field>
        </div>
      </Section>
      <Section title={t('settings.startup')}>
        <ResourceView resource={status} compact>
          {(s) => (
            <>
              <Toggle
                label={t('settings.autostart')}
                description={t('settings.autostart.hint')}
                checked={s.autostart}
                disabled={saving}
                onChange={(v) => void onAutostart(v)}
              />
              {error && <p className="form-error" role="alert">{t('settings.saveFailed', { error })}</p>}
            </>
          )}
        </ResourceView>
      </Section>
    </>
  );
}
