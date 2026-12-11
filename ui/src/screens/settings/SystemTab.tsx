import { getStatus } from '../../api/commands';
import { Badge, ResourceView, Section } from '../../components';
import { useResource } from '../../hooks/useResource';
import { useI18n } from '../../i18n';
import { formatClock } from '../../lib/format';
import { describeStatus } from '../../shell/TopBar';
import { AwSystemDetails } from '../AwPortNotice';

export function SystemTab() {
  const { t, locale } = useI18n();
  const res = useResource(getStatus, [], 5000);
  return (
    <Section title={t('settings.tab.system')}>
      <ResourceView resource={res}>
        {(s) => {
          const aw = s.activitywatch;
          return (
            <dl className="kv">
              <dt>{t('about.version')}</dt>
              <dd className="mono">{__APP_VERSION__}</dd>
              <dt>{t('system.recorder')}</dt>
              <dd>{describeStatus(s, t).text}</dd>
              <dt>{t('system.platform')}</dt>
              <dd>{s.recorder.platform_supported ? <Badge tone="success">{t('system.supported')}</Badge> : <Badge tone="warning">{t('system.unsupported')}</Badge>}</dd>
              {s.recorder.current_since !== null && (
                <>
                  <dt>{t('system.since')}</dt>
                  <dd>{formatClock(s.recorder.current_since, locale)}</dd>
                </>
              )}
              <dt>{t('system.aw')}</dt>
              <dd>
                {!aw.enabled ? (
                  <Badge>{t('state.off')}</Badge>
                ) : aw.listening ? (
                  <Badge tone="success">{t('system.aw.listening', { port: aw.port })}</Badge>
                ) : (
                  <Badge tone="danger">{t('system.aw.busy', { port: aw.port })}</Badge>
                )}
                <AwSystemDetails aw={aw} />
              </dd>
              <dt>{t('settings.autostart')}</dt>
              <dd>{s.autostart ? t('state.on') : t('state.off')}</dd>
              <dt>{t('system.dataDir')}</dt>
              <dd className="mono break-all">{s.data_dir}</dd>
            </dl>
          );
        }}
      </ResourceView>
    </Section>
  );
}
