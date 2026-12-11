// A hash router: "#/analytics", "#/settings/privacy". Works the same in the
// Tauri window and a plain browser, with no server routing.

import { useEffect, useState } from 'react';

export const PAGES = [
  'home',
  'timeline',
  'analytics',
  'categories',
  'calendar',
  'breaks',
  'achievements',
  'settings',
  'about',
] as const;
export type Page = (typeof PAGES)[number];

export interface Route {
  page: Page;
  /** Sub-section, e.g. the settings tab. */
  sub: string | null;
}

export function parseHash(hash: string): Route {
  const parts = hash.replace(/^#\/?/, '').split('/').filter(Boolean);
  const page = (PAGES as readonly string[]).includes(parts[0] ?? '') ? (parts[0] as Page) : 'home';
  return { page, sub: parts[1] ?? null };
}

export function href(page: Page, sub?: string): string {
  return sub ? `#/${page}/${sub}` : `#/${page}`;
}

export function navigate(page: Page, sub?: string): void {
  window.location.hash = href(page, sub);
}

export function useRoute(): Route {
  const [route, setRoute] = useState<Route>(() => parseHash(window.location.hash));
  useEffect(() => {
    const on = () => setRoute(parseHash(window.location.hash));
    window.addEventListener('hashchange', on);
    return () => window.removeEventListener('hashchange', on);
  }, []);
  return route;
}
