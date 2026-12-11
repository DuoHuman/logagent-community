// Settings writes, the onboarding flag, starter category names, the
// language stored in the config and external links.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { I18nProvider, translate, useI18n } from '../i18n';
import type { AppConfig } from '../api/types';

const invokeMock = vi.fn();
vi.mock('@tauri-apps/api/tauri', () => ({ invoke: (...a: unknown[]) => invokeMock(...a) }));
vi.mock('@tauri-apps/api/event', () => ({ listen: () => Promise.resolve(() => undefined) }));
const openMock = vi.fn();
vi.mock('@tauri-apps/api/shell', () => ({ open: (...a: unknown[]) => openMock(...a) }));

import { BreaksTab, checkBreakSettings } from '../screens/settings/BreaksTab';
import { PrivacyTab } from '../screens/settings/PrivacyTab';
import { needsOnboarding } from '../screens/onboarding/Onboarding';
import { categoryName, STARTER_NAMES } from '../lib/category';
import { isAllowedLink, openExternal } from '../lib/links';
import { breakSettingsOf } from '../api/commands';
import { MOCK_CONFIG } from '../api/mock/fixtures';
import { PREF_ONBOARDED } from '../lib/storage';

function inTauri() {
  (window as unknown as Record<string, unknown>).__TAURI_IPC__ = () => undefined;
}

function config(patch: Partial<AppConfig> = {}): AppConfig {
  return { ...structuredClone(MOCK_CONFIG), ...patch };
}

/** Answer get_config with `cfg`; writes return `cfg` too. */
function backend(cfg: AppConfig) {
  invokeMock.mockImplementation((cmd: string) => {
    if (cmd === 'get_break_state') return Promise.reject('command get_break_state not found');
    return Promise.resolve(cfg);
  });
}

beforeEach(() => {
  invokeMock.mockReset();
  openMock.mockReset();
  inTauri();
});
afterEach(() => {
  delete (window as unknown as Record<string, unknown>).__TAURI_IPC__;
});

describe('starter category names', () => {
  it('match the starter set in the Rust schema', () => {
    const src = readFileSync(resolve(process.cwd(), '../src-tauri/src/db/schema.rs'), 'utf8');
    const block = src.slice(src.indexOf('pub const STARTER_CATEGORIES'), src.indexOf('];', src.indexOf('pub const STARTER_CATEGORIES')));
    const pairs = [...block.matchAll(/\(\s*(\d+),\s*"([^"]+)"/g)].map((m) => [Number(m[1]), m[2]]);
    expect(pairs).toHaveLength(18);
    expect(Object.fromEntries(pairs)).toEqual(STARTER_NAMES);
  });

  it('are shown in the UI language unless the user renamed them', () => {
    const ru = (k: string) => translate('ru', k);
    expect(categoryName({ category_id: 1, name: 'Development' }, ru)).toBe('Разработка');
    expect(categoryName({ category_id: 18, name: 'Idle' }, ru)).toBe('Простой');
    expect(categoryName({ category_id: 1, name: 'Coding' }, ru)).toBe('Coding');
    expect(categoryName({ category_id: 40, name: 'Development' }, ru)).toBe('Development');
    expect(categoryName({ category_id: null, name: 'Uncategorized' }, ru)).toBe('Без категории');
  });
});

describe('break settings', () => {
  it('saves an edited schedule through update_break_settings', async () => {
    backend(config());
    render(<I18nProvider><BreaksTab /></I18nProvider>);
    const every = await screen.findByLabelText('Short break: every');
    fireEvent.change(every, { target: { value: '45' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith('update_break_settings', expect.anything()));
    const call = invokeMock.mock.calls.find((c) => c[0] === 'update_break_settings')!;
    const sent = (call[1] as { settings: { short: { interval_secs: number }; micro: unknown } }).settings;
    expect(sent.short.interval_secs).toBe(45 * 60);
    expect(sent).not.toHaveProperty('dnd');
  });

  it('refuses values the backend would refuse', () => {
    const t = (k: string, v?: Record<string, string | number>) => translate('en', k, v);
    const s = breakSettingsOf(config())!;
    expect(checkBreakSettings(s, t)).toBeNull();
    expect(checkBreakSettings({ ...s, micro: { ...s.micro, duration_secs: 1200 } }, t)).toMatch(/shorter than the interval/);
    expect(checkBreakSettings({ ...s, warning_secs: NaN }, t)).toMatch(/warning/);
  });
});

describe('privacy', () => {
  it('a switch writes the privacy section', async () => {
    backend(config());
    render(<I18nProvider><PrivacyTab /></I18nProvider>);
    fireEvent.click(await screen.findByRole('switch', { name: 'Full website addresses' }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith('update_privacy_settings', {
        settings: expect.objectContaining({ record_urls: false, record_window_titles: true }),
      }),
    );
  });
});

describe('onboarding flag', () => {
  it('comes from the config', async () => {
    backend(config({ onboarding_completed: true }));
    expect(await needsOnboarding()).toBe(false);
    backend(config({ onboarding_completed: false }));
    expect(await needsOnboarding()).toBe(true);
  });

  it('an old localStorage flag moves into the config', async () => {
    window.localStorage.setItem(PREF_ONBOARDED, '1');
    backend(config({ onboarding_completed: false }));
    expect(await needsOnboarding()).toBe(false);
    expect(invokeMock).toHaveBeenCalledWith('set_onboarding_completed', { completed: true });
  });

  it('without a backend falls back to localStorage', async () => {
    delete (window as unknown as Record<string, unknown>).__TAURI_IPC__;
    expect(await needsOnboarding()).toBe(true);
    window.localStorage.setItem(PREF_ONBOARDED, '1');
    expect(await needsOnboarding()).toBe(false);
  });
});

describe('language in the config', () => {
  function Probe() {
    const { lang, setPref } = useI18n();
    return (
      <>
        <span data-testid="lang">{lang}</span>
        <button onClick={() => setPref('en')}>en</button>
      </>
    );
  }

  it('is read at startup and written on change', async () => {
    backend(config({ language: 'ru' }));
    render(<I18nProvider><Probe /></I18nProvider>);
    await waitFor(() => expect(screen.getByTestId('lang')).toHaveTextContent('ru'));
    fireEvent.click(screen.getByText('en'));
    expect(screen.getByTestId('lang')).toHaveTextContent('en');
    expect(invokeMock).toHaveBeenCalledWith('set_language', { language: 'en' });
  });

  it('an old localStorage choice moves into the config', async () => {
    window.localStorage.setItem('lac.lang', 'ru');
    backend(config({ language: 'system' }));
    render(<I18nProvider><Probe /></I18nProvider>);
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith('set_language', { language: 'ru' }));
    expect(screen.getByTestId('lang')).toHaveTextContent('ru');
  });
});

describe('external links', () => {
  it('only https and mailto are opened, through the shell', async () => {
    expect(isAllowedLink('https://example.org')).toBe(true);
    expect(isAllowedLink('mailto:a@b.c')).toBe(true);
    expect(isAllowedLink('http://example.org')).toBe(false);
    expect(isAllowedLink('file:///C:/')).toBe(false);
    await openExternal('https://example.org');
    expect(openMock).toHaveBeenCalledWith('https://example.org');
    await expect(openExternal('javascript:alert(1)')).rejects.toThrow();
  });
});
