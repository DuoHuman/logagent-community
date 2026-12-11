import { useEffect, useState } from 'react';
import type { ComponentType } from 'react';
import { useT } from './i18n';
import { StatusProvider } from './hooks/useStatus';
import { Sidebar } from './shell/Sidebar';
import { TopBar } from './shell/TopBar';
import { useRoute } from './shell/router';
import type { Page } from './shell/router';
import { About } from './screens/About';
import { Achievements } from './screens/Achievements';
import { Analytics } from './screens/Analytics';
import { Breaks } from './screens/Breaks';
import { Calendar } from './screens/Calendar';
import { Categories } from './screens/Categories';
import { Home } from './screens/Home';
import { Timeline } from './screens/Timeline';
import { Settings } from './screens/settings/Settings';
import { Onboarding, needsOnboarding } from './screens/onboarding/Onboarding';
import { MOCK } from './api/invoke';
import { useEventSounds } from './hooks/useSounds';
import { CategoryAssignProvider } from './screens/CategoryAssign';
import { ProgressToasts } from './screens/ProgressToasts';

const SCREENS: Record<Exclude<Page, 'settings'>, ComponentType> = {
  home: Home,
  timeline: Timeline,
  analytics: Analytics,
  categories: Categories,
  calendar: Calendar,
  breaks: Breaks,
  achievements: Achievements,
  about: About,
};

export function App() {
  const t = useT();
  const route = useRoute();
  useEventSounds();
  // Unknown until the config is read, so the introduction never flashes.
  const [onboarding, setOnboarding] = useState(false);
  useEffect(() => {
    let alive = true;
    void needsOnboarding().then((need) => alive && setOnboarding(need));
    return () => {
      alive = false;
    };
  }, []);
  const Screen = route.page === 'settings' ? null : SCREENS[route.page];

  return (
    <StatusProvider>
      <CategoryAssignProvider>
      <div className="app">
        <a className="skip-link" href="#main">{t('a11y.skip')}</a>
        <Sidebar current={route.page} />
        <div className="main-col">
          <TopBar title={t(`nav.${route.page}`)} />
          <main id="main" className="content" tabIndex={-1}>
            {Screen ? <Screen key={route.page} /> : <Settings sub={route.sub} />}
          </main>
          {MOCK && <div className="mock-flag" aria-hidden="true">MOCK</div>}
        </div>
      </div>
      <ProgressToasts />
      {onboarding && <Onboarding onDone={() => setOnboarding(false)} />}
      </CategoryAssignProvider>
    </StatusProvider>
  );
}
