import { useEffect, useState } from 'react';
import { Trash2 } from 'lucide-react';
import { getConfig, privacySettingsOf, setAfkThreshold, updatePrivacySettings } from '../../api/commands';
import type { AppConfig, PrivacySettings } from '../../api/types';
import { LIMITS } from '../../api/types';
import { Button, Field, IconButton, Input, ResourceView, Section, Table, Toggle } from '../../components';
import { useConfigWrite } from '../../hooks/useConfigWrite';
import { useResource } from '../../hooks/useResource';
import { useStatus } from '../../hooks/useStatus';
import { useT } from '../../i18n';
import { UnitInput } from './BreaksTab';

type ListKey = 'ignored_apps' | 'masked_title_apps';

export function TrackingTab() {
  const t = useT();
  const { status, toggling, setTrackingEnabled } = useStatus();
  const config = useResource(getConfig, []);
  const write = useConfigWrite(config.reload);

  return (
    <>
      <Section title={t('settings.tracking')}>
        <ResourceView resource={status} compact>
          {(s) => (
            <Toggle
              label={t('settings.tracking.enabled')}
              description={s.recorder.platform_supported ? t('settings.tracking.enabled.hint') : t('status.unsupported')}
              checked={!s.recorder.paused}
              disabled={toggling || !s.recorder.platform_supported}
              onChange={(v) => void setTrackingEnabled(v)}
            />
          )}
        </ResourceView>
      </Section>
      <ResourceView resource={config}>
        {(c) => (
          <>
            <Section title={t('settings.tracking.details')}>
              <AfkForm config={c} busy={write.busy} onSave={(secs) => void write.run(() => setAfkThreshold(secs))} />
              <dl className="kv kv-spaced">
                <dt>{t('settings.tracking.poll')}</dt>
                <dd>{t('unit.sec', { n: c.tracking.poll_interval_ms / 1000 })}</dd>
              </dl>
            </Section>
            <Section title={t('settings.ignored')}>
              <AppList
                apps={c.privacy.ignored_apps}
                empty={t('settings.ignored.empty')}
                busy={write.busy}
                onChange={(apps) => void write.run(() => updatePrivacySettings(withList(c, 'ignored_apps', apps)))}
              />
            </Section>
            <Section title={t('settings.masked')}>
              <AppList
                apps={c.privacy.masked_title_apps}
                empty={t('settings.masked.empty')}
                busy={write.busy}
                onChange={(apps) => void write.run(() => updatePrivacySettings(withList(c, 'masked_title_apps', apps)))}
              />
            </Section>
            {write.error && <p className="form-error" role="alert">{t('settings.saveFailed', { error: write.error })}</p>}
          </>
        )}
      </ResourceView>
    </>
  );
}

function withList(c: AppConfig, key: ListKey, apps: string[]): PrivacySettings {
  return { ...privacySettingsOf(c), [key]: apps };
}

function AfkForm({ config, busy, onSave }: { config: AppConfig; busy: boolean; onSave: (secs: number) => void }) {
  const t = useT();
  const saved = config.tracking.afk_threshold_secs;
  const [secs, setSecs] = useState(saved);
  useEffect(() => setSecs(saved), [saved]);
  const [lo, hi] = LIMITS.afkSecs;
  const valid = Number.isFinite(secs) && secs >= lo && secs <= hi;
  return (
    <div className="form">
      <Field label={t('settings.tracking.afk')} hint={t('settings.tracking.afk.hint')}>
        {(id) => (
          <span className="toolbar">
            <UnitInput id={id} secs={secs} unit={60} min={60} max={hi} disabled={busy} onChange={setSecs} />
            <Button size="sm" disabled={busy || !valid || secs === saved} onClick={() => onSave(secs)}>{t('action.save')}</Button>
          </span>
        )}
      </Field>
    </div>
  );
}

function AppList({ apps, empty, busy, onChange }: { apps: string[]; empty: string; busy: boolean; onChange: (apps: string[]) => void }) {
  const t = useT();
  const [entry, setEntry] = useState('');
  const add = () => {
    const app = entry.trim();
    if (!app) return;
    if (!apps.some((a) => a.toLowerCase() === app.toLowerCase())) onChange([...apps, app]);
    setEntry('');
  };
  return (
    <div className="stack-sm">
      {apps.length === 0 ? (
        <p className="muted">{empty}</p>
      ) : (
        <Table
          dense
          rows={apps}
          rowKey={(a) => a}
          columns={[
            { key: 'app', header: t('col.app'), render: (a) => <span className="mono">{a}</span> },
            {
              key: 'remove',
              header: <span className="visually-hidden">{t('action.remove')}</span>,
              width: '56px',
              align: 'right',
              render: (a) => (
                <IconButton label={t('settings.apps.remove', { app: a })} icon={<Trash2 size={14} />} disabled={busy} onClick={() => onChange(apps.filter((x) => x !== a))} />
              ),
            },
          ]}
        />
      )}
      <form
        className="toolbar"
        onSubmit={(e) => {
          e.preventDefault();
          add();
        }}
      >
        <Input aria-label={t('settings.apps.add.label')} placeholder={t('settings.apps.add.placeholder')} value={entry} maxLength={260} onChange={(e) => setEntry(e.target.value)} disabled={busy} />
        <Button size="sm" type="submit" disabled={busy || entry.trim() === ''}>{t('action.add')}</Button>
      </form>
    </div>
  );
}
