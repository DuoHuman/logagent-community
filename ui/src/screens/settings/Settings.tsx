import { PageHeader, Tabs } from '../../components';
import type { TabItem } from '../../components';
import { useT } from '../../i18n';
import { navigate } from '../../shell/router';
import { BreaksTab } from './BreaksTab';
import { GeneralTab } from './GeneralTab';
import { NotificationsTab } from './NotificationsTab';
import { PrivacyTab } from './PrivacyTab';
import { SystemTab } from './SystemTab';
import { TrackingTab } from './TrackingTab';

export const SETTINGS_TABS = ['general', 'tracking', 'breaks', 'notifications', 'privacy', 'system'] as const;
export type SettingsTab = (typeof SETTINGS_TABS)[number];

const PANELS: Record<SettingsTab, () => JSX.Element> = {
  general: GeneralTab,
  tracking: TrackingTab,
  breaks: BreaksTab,
  notifications: NotificationsTab,
  privacy: PrivacyTab,
  system: SystemTab,
};

export function Settings({ sub }: { sub: string | null }) {
  const t = useT();
  const tab: SettingsTab = (SETTINGS_TABS as readonly string[]).includes(sub ?? '') ? (sub as SettingsTab) : 'general';
  const items: TabItem<SettingsTab>[] = SETTINGS_TABS.map((k) => ({ key: k, label: t(`settings.tab.${k}`) }));
  const Panel = PANELS[tab];
  return (
    <div className="page page-narrow">
      <PageHeader title={t('nav.settings')} />
      <Tabs idPrefix="settings" label={t('nav.settings')} items={items} value={tab} onChange={(k) => navigate('settings', k)} />
      <div role="tabpanel" id="settings-panel" aria-labelledby={`settings-tab-${tab}`} className="tabpanel">
        <Panel />
      </div>
    </div>
  );
}
