import { getConfig, getStatus, privacySettingsOf, updatePrivacySettings } from '../../api/commands';
import { ResourceView, Section, Toggle } from '../../components';
import { useConfigWrite } from '../../hooks/useConfigWrite';
import { useResource } from '../../hooks/useResource';
import { useT } from '../../i18n';

// The two switches write the privacy section of config.json; the recorder
// and the browser-extension endpoint follow them at once.
export function PrivacyTab() {
  const t = useT();
  const config = useResource(getConfig, []);
  const status = useResource(getStatus, []);
  const write = useConfigWrite(config.reload);
  return (
    <>
      <Section title={t('settings.privacy.recorded')}>
        <ResourceView resource={config} compact>
          {(c) => (
            <>
              <Toggle
                label={t('privacy.titles')}
                description={t('privacy.titles.hint')}
                checked={c.privacy.record_window_titles}
                disabled={write.busy}
                onChange={(v) => void write.run(() => updatePrivacySettings({ ...privacySettingsOf(c), record_window_titles: v }))}
              />
              <Toggle
                label={t('privacy.urls')}
                description={t('privacy.urls.hint')}
                checked={c.privacy.record_urls}
                disabled={write.busy}
                onChange={(v) => void write.run(() => updatePrivacySettings({ ...privacySettingsOf(c), record_urls: v }))}
              />
              <p className="field-hint">{t('privacy.forward')}</p>
              {write.error && <p className="form-error" role="alert">{t('settings.saveFailed', { error: write.error })}</p>}
            </>
          )}
        </ResourceView>
      </Section>
      <Section title={t('settings.privacy.never')}>
        <ul className="bullets">
          <li>{t('privacy.never.input')}</li>
          <li>{t('privacy.never.media')}</li>
          <li>{t('privacy.never.guess')}</li>
          <li>{t('privacy.never.network')}</li>
        </ul>
      </Section>
      <Section title={t('settings.privacy.data')}>
        <ResourceView resource={status} compact>
          {(s) => (
            <dl className="kv">
              <dt>{t('system.dataDir')}</dt>
              <dd className="mono break-all">{s.data_dir}</dd>
            </dl>
          )}
        </ResourceView>
      </Section>
    </>
  );
}
