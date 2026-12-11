import { useRef } from 'react';
import type { KeyboardEvent } from 'react';
import { CalendarDays, ChartColumn, Coffee, House, Info, Rows3, Settings, Tags, Trophy } from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import { useT } from '../i18n';
import { href } from './router';
import type { Page } from './router';

const ITEMS: { page: Page; icon: LucideIcon }[] = [
  { page: 'home', icon: House },
  { page: 'timeline', icon: Rows3 },
  { page: 'analytics', icon: ChartColumn },
  { page: 'categories', icon: Tags },
  { page: 'calendar', icon: CalendarDays },
  { page: 'breaks', icon: Coffee },
  { page: 'achievements', icon: Trophy },
];
const FOOTER: { page: Page; icon: LucideIcon }[] = [
  { page: 'settings', icon: Settings },
  { page: 'about', icon: Info },
];

/** Left navigation. Links are tabbable; Up/Down/Home/End move between them. */
export function Sidebar({ current }: { current: Page }) {
  const t = useT();
  const navRef = useRef<HTMLElement>(null);

  const onKeyDown = (e: KeyboardEvent<HTMLElement>) => {
    const links = [...(navRef.current?.querySelectorAll<HTMLAnchorElement>('a.nav-link') ?? [])];
    const i = links.indexOf(document.activeElement as HTMLAnchorElement);
    if (i < 0) return;
    let next = -1;
    if (e.key === 'ArrowDown') next = (i + 1) % links.length;
    else if (e.key === 'ArrowUp') next = (i - 1 + links.length) % links.length;
    else if (e.key === 'Home') next = 0;
    else if (e.key === 'End') next = links.length - 1;
    if (next < 0) return;
    e.preventDefault();
    links[next].focus();
  };

  const link = ({ page, icon: Icon }: { page: Page; icon: LucideIcon }) => (
    <li key={page}>
      <a className={`nav-link${current === page ? ' is-active' : ''}`} href={href(page)} aria-current={current === page ? 'page' : undefined}>
        <Icon size={16} aria-hidden="true" />
        <span>{t(`nav.${page}`)}</span>
      </a>
    </li>
  );

  return (
    <nav ref={navRef} className="sidebar" aria-label={t('nav.label')} onKeyDown={onKeyDown}>
      <div className="brand">
        <span className="brand-mark" aria-hidden="true">LA</span>
        <span className="brand-name">{t('app.name')}</span>
      </div>
      <ul className="nav-list">{ITEMS.map(link)}</ul>
      <ul className="nav-list nav-footer">{FOOTER.map(link)}</ul>
    </nav>
  );
}
