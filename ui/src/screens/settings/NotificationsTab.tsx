import { Volume2 } from 'lucide-react';
import { breakSettingsOf, getConfig, previewProgressToast, setGamificationEnabled, setProgressToasts, updateBreakSettings } from '../../api/commands';
import { Button, EmptyState, ResourceView, Section, Table, Toggle } from '../../components';
import { useConfigWrite } from '../../hooks/useConfigWrite';
import { useResource } from '../../hooks/useResource';
import { useT } from '../../i18n';
import { playSound, SOUND_KEYS } from '../../lib/sounds';

// Sounds (`breaks.sounds`) and progress events (`gamification.enabled`) are
// saved to config.json. Each sound can be previewed here.
export function NotificationsTab() {
  const t = useT();
  const config = useResource(getConfig, []);
  const write = useConfigWrite(config.reload);
  return (
    <>
      <Section title={t('settings.sounds')}>
        <ResourceView resource={config} compact>
          {(c) =>
            c.breaks ? (
              <>
                <Toggle
                  label={t('settings.sounds.enabled')}
                  description={t('settings.sounds.hint')}
                  checked={c.breaks.sounds}
                  disabled={write.busy}
                  onChange={(v) => {
                    const s = breakSettingsOf(c);
                    if (s) void write.run(() => updateBreakSettings({ ...s, sounds: v }));
                  }}
                />
                {c.gamification && (
                  <Toggle
                    label={t('settings.progress.enabled')}
                    description={t('settings.progress.hint')}
                    checked={c.gamification.enabled}
                    disabled={write.busy}
                    onChange={(v) => void write.run(() => setGamificationEnabled(v))}
                  />
                )}
                {c.gamification && (
                  <>
                    <Toggle
                      label={t('settings.toasts.enabled')}
                      description={t('settings.toasts.hint')}
                      checked={c.gamification.toasts ?? true}
                      disabled={write.busy || !c.gamification.enabled}
                      onChange={(v) => void write.run(() => setProgressToasts(v))}
                    />
                    <div className="toolbar">
                      <Button size="sm" onClick={() => void previewProgressToast(0).catch(() => undefined)}>{t('settings.toasts.preview')}</Button>
                      <Button size="sm" onClick={() => void previewProgressToast(5).catch(() => undefined)}>{t('settings.toasts.previewHidden')}</Button>
                    </div>
                  </>
                )}
                {write.error && <p className="form-error" role="alert">{t('settings.saveFailed', { error: write.error })}</p>}
              </>
            ) : (
              <EmptyState compact title={t('state.unavailable.title')}>{t('settings.notifications.unavailable')}</EmptyState>
            )
          }
        </ResourceView>
      </Section>
      <Section title={t('settings.sounds.preview')}>
        <Table
          caption={t('settings.sounds.preview')}
          rows={[...SOUND_KEYS]}
          rowKey={(k) => k}
          dense
          columns={[
            { key: 'name', header: t('col.name'), render: (k) => t(`sound.${k}`) },
            {
              key: 'play',
              header: <span className="visually-hidden">{t('settings.sounds.play')}</span>,
              width: '110px',
              align: 'right',
              render: (k) => (
                <Button size="sm" icon={<Volume2 size={14} />} onClick={() => playSound(k)}>{t('settings.sounds.play')}</Button>
              ),
            },
          ]}
        />
      </Section>
    </>
  );
}
