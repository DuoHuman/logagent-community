// Screens show an "unavailable" empty state, never fake data, when a
// command is missing; and an error state when an existing command fails.

import { render, screen } from '@testing-library/react';
import { I18nProvider } from '../i18n';

const invokeMock = vi.fn();
vi.mock('@tauri-apps/api/tauri', () => ({ invoke: (...a: unknown[]) => invokeMock(...a) }));

import { Categories } from '../screens/Categories';
import { Home } from '../screens/Home';
import { StatusProvider } from '../hooks/useStatus';
import type { BasicUsage } from '../api/types';

function inTauri() {
  (window as unknown as Record<string, unknown>).__TAURI_IPC__ = () => undefined;
}

function usage(start: number, end: number): BasicUsage {
  return {
    start,
    end,
    active_ms: 125 * 60000,
    afk_ms: 15 * 60000,
    by_app: [{ app: 'code.exe', duration_ms: 125 * 60000, category_id: null }],
    by_domain: [],
    by_category: [{ category_id: null, name: 'Uncategorized', color: '#6B7280', duration_ms: 125 * 60000 }],
  };
}

beforeEach(() => {
  invokeMock.mockReset();
  inTauri();
});
afterEach(() => {
  delete (window as unknown as Record<string, unknown>).__TAURI_IPC__;
});

describe('missing and failing commands', () => {
  it('a screen whose command is missing shows "not available yet"', async () => {
    invokeMock.mockRejectedValue('command list_categories not found');
    render(<I18nProvider><Categories /></I18nProvider>);
    expect(await screen.findByText('Not available yet')).toBeInTheDocument();
    expect(screen.getByText('Category editing arrives in a later version.')).toBeInTheDocument();
    expect(screen.queryByRole('table')).not.toBeInTheDocument();
  });

  it('a data command that exists but fails shows an error, not "unavailable"', async () => {
    invokeMock.mockRejectedValue('database is locked');
    render(<I18nProvider><Categories /></I18nProvider>);
    expect(await screen.findByText('Could not load data')).toBeInTheDocument();
    expect(screen.queryByText('Not available yet')).not.toBeInTheDocument();
  });

  it('outside Tauri (no mock) every screen is unavailable', async () => {
    delete (window as unknown as Record<string, unknown>).__TAURI_IPC__;
    render(<I18nProvider><Categories /></I18nProvider>);
    expect(await screen.findByText('Not available yet')).toBeInTheDocument();
    expect(invokeMock).not.toHaveBeenCalled();
  });

  it('Home shows real KPIs and placeholder slots for missing commands', async () => {
    invokeMock.mockImplementation((cmd: string, args?: { start: number; end: number }) => {
      if (cmd === 'get_basic_usage') return Promise.resolve(usage(args!.start, args!.end));
      if (cmd === 'get_status') return Promise.reject('db busy');
      return Promise.reject(`command ${cmd} not found`);
    });
    render(<I18nProvider><StatusProvider><Home /></StatusProvider></I18nProvider>);
    expect((await screen.findAllByText('2 h 05 min')).length).toBeGreaterThan(0);
    expect(screen.getByText('15 min')).toBeInTheDocument();
    expect(screen.getByText('89%')).toBeInTheDocument();
    // Untranslated backend name is replaced.
    expect(screen.getAllByText('Uncategorized').length).toBeGreaterThan(0);
    expect(await screen.findByText('Break reminders arrive in a later version.')).toBeInTheDocument();
    expect(screen.getByText('Achievements arrive in a later version.')).toBeInTheDocument();
  });

  it('an existing command that fails shows an error with retry', async () => {
    invokeMock.mockRejectedValue('database is locked');
    render(<I18nProvider><StatusProvider><Home /></StatusProvider></I18nProvider>);
    expect((await screen.findAllByText('Could not load data')).length).toBeGreaterThan(0);
    expect(screen.getAllByText('database is locked').length).toBeGreaterThan(0);
    expect(screen.getAllByRole('button', { name: 'Try again' }).length).toBeGreaterThan(0);
  });
});
