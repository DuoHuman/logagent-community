import '@testing-library/jest-dom/vitest';
import { afterEach, vi } from 'vitest';
import { cleanup } from '@testing-library/react';

// jsdom has no matchMedia; tests drive the "system" theme through this stub.
let systemDark = false;
const listeners = new Set<(e: MediaQueryListEvent) => void>();

export function setSystemDark(dark: boolean): void {
  systemDark = dark;
  for (const l of listeners) l({ matches: dark } as MediaQueryListEvent);
}

Object.defineProperty(window, 'matchMedia', {
  writable: true,
  value: vi.fn((query: string) => ({
    get matches() {
      return query.includes('dark') ? systemDark : false;
    },
    media: query,
    onchange: null,
    addEventListener: (_: string, l: (e: MediaQueryListEvent) => void) => listeners.add(l),
    removeEventListener: (_: string, l: (e: MediaQueryListEvent) => void) => listeners.delete(l),
    addListener: (l: (e: MediaQueryListEvent) => void) => listeners.add(l),
    removeListener: (l: (e: MediaQueryListEvent) => void) => listeners.delete(l),
    dispatchEvent: () => false,
  })),
});

afterEach(() => {
  cleanup();
  try {
    window.localStorage.clear();
  } catch {
    /* storage unavailable */
  }
  document.documentElement.removeAttribute('data-theme');
  setSystemDark(false);
});
