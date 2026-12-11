// Clicking an application or a website opens the category dialog; saving
// calls assign_category, reports how many segments changed and reloads the
// data; errors keep the dialog open. Also the ActivityWatch port banner.

import { fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { I18nProvider } from '../i18n';

const invokeMock = vi.fn();
vi.mock('@tauri-apps/api/tauri', () => ({ invoke: (...a: unknown[]) => invokeMock(...a) }));

import { CategoryAssignProvider } from '../screens/CategoryAssign';
import { AppsTable, DomainsTable } from '../screens/UsageTables';
import { AwPortBanner } from '../screens/AwPortNotice';
import { StatusProvider } from '../hooks/useStatus';
import { DATA_CHANGED } from '../lib/dataChanged';
import type { Category } from '../api/contracts';
import type { AppStatus, BasicUsage } from '../api/types';

const CATS: Category[] = [
  { id: 1, name: 'Development', description: null, color: '#10B981', label: 'productive', is_starter: true, rule_count: 3 },
  { id: 9, name: 'Entertainment', description: null, color: '#EF4444', label: 'distractive', is_starter: true, rule_count: 2 },
];

function usage(start: number, end: number): BasicUsage {
  return {
    start,
    end,
    active_ms: 90 * 60000,
    afk_ms: 0,
    by_app: [{ app: 'chrome.exe', duration_ms: 65 * 60000, category_id: 1 }],
    by_domain: [{ domain: 'youtube.com', duration_ms: 25 * 60000, category_id: 9 }],
    by_category: [],
  };
}

type Handler = (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
function backend(extra?: Handler) {
  invokeMock.mockImplementation((cmd: string, args?: Record<string, unknown>) => {
    if (extra) {
      const r = extra(cmd, args);
      if (r) return r;
    }
    if (cmd === 'list_categories') return Promise.resolve(CATS);
    if (cmd === 'get_basic_usage') return Promise.resolve(usage(Number(args?.start), Number(args?.end)));
    return Promise.reject(`command ${cmd} not found`);
  });
}

beforeEach(() => {
  invokeMock.mockReset();
  (window as unknown as Record<string, unknown>).__TAURI_IPC__ = () => undefined;
});
afterEach(() => {
  delete (window as unknown as Record<string, unknown>).__TAURI_IPC__;
});

function renderTables() {
  const u = usage(0, 1);
  return render(
    <I18nProvider>
      <CategoryAssignProvider>
        <AppsTable rows={u.by_app} total={u.active_ms} />
        <DomainsTable rows={u.by_domain} total={u.active_ms} />
      </CategoryAssignProvider>
    </I18nProvider>,
  );
}

describe('category dialog', () => {
  it('opens on a click with the name, time today and current category', async () => {
    backend();
    renderTables();
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'chrome.exe' }));
    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).getByTestId('assign-name')).toHaveTextContent('chrome.exe');
    expect(await within(dialog).findByText('1 h 05 min')).toBeInTheDocument();
    expect(within(dialog).getAllByText('Development').length).toBeGreaterThan(0);
    // Every category is offered, the current one is selected.
    expect(within(dialog).getByRole('radio', { name: /Development/ })).toBeChecked();
    expect(within(dialog).getByRole('radio', { name: /Entertainment/ })).not.toBeChecked();
    // Nothing changed yet: Save is off.
    expect(within(dialog).getByRole('button', { name: 'Save' })).toBeDisabled();
  });

  it('saves through assign_category, shows the count and reloads the data', async () => {
    const changed = vi.fn();
    window.addEventListener(DATA_CHANGED, changed);
    backend((cmd) =>
      cmd === 'assign_category'
        ? Promise.resolve({ rule: null, reclassified: 7 })
        : (undefined as unknown as Promise<unknown>),
    );
    renderTables();
    fireEvent.click(screen.getByRole('button', { name: 'youtube.com' }));
    const dialog = await screen.findByRole('dialog');
    fireEvent.click(await within(dialog).findByRole('radio', { name: /Development/ }));
    fireEvent.click(within(dialog).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
    expect(invokeMock).toHaveBeenCalledWith('assign_category', { kind: 'domain', key: 'youtube.com', categoryId: 1 });
    expect(screen.getByRole('status')).toHaveTextContent('Saved. 7 recorded segments were re-categorized.');
    expect(changed).toHaveBeenCalledTimes(1);
    window.removeEventListener(DATA_CHANGED, changed);
  });

  it('keeps the dialog open and shows the error when saving fails', async () => {
    backend((cmd) =>
      cmd === 'assign_category' ? Promise.reject('category 9 does not exist') : (undefined as unknown as Promise<unknown>),
    );
    renderTables();
    fireEvent.click(screen.getByRole('button', { name: 'chrome.exe' }));
    const dialog = await screen.findByRole('dialog');
    fireEvent.click(await within(dialog).findByRole('radio', { name: /Entertainment/ }));
    fireEvent.click(within(dialog).getByRole('button', { name: 'Save' }));
    expect(await within(dialog).findByRole('alert')).toHaveTextContent('category 9 does not exist');
    expect(screen.getByRole('dialog')).toBeInTheDocument();
    expect(invokeMock).toHaveBeenCalledWith('assign_category', { kind: 'app', key: 'chrome.exe', categoryId: 9 });
  });

  it('shows the error when categories cannot be loaded', async () => {
    backend((cmd) => (cmd === 'list_categories' ? Promise.reject('database is locked') : (undefined as unknown as Promise<unknown>)));
    renderTables();
    fireEvent.click(screen.getByRole('button', { name: 'chrome.exe' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('database is locked');
  });
});

describe('ActivityWatch port banner', () => {
  const status = (aw: Partial<AppStatus['activitywatch']>): AppStatus => ({
    recorder: { platform_supported: true, paused: false, away: false, current_app: null, current_since: null, fullscreen: false },
    activitywatch: { enabled: true, port: 5600, listening: true, error: null, port_busy: false, extension_port: 5600, ...aw },
    autostart: false,
    data_dir: 'x',
  });

  it('is hidden while the API listens on the extension port', async () => {
    backend((cmd) => (cmd === 'get_status' ? Promise.resolve(status({})) : (undefined as unknown as Promise<unknown>)));
    render(<I18nProvider><StatusProvider><AwPortBanner /></StatusProvider></I18nProvider>);
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith('get_status', undefined));
    expect(screen.queryByRole('region')).not.toBeInTheDocument();
  });

  it('explains a busy port and moves the API to another port', async () => {
    backend((cmd, args) => {
      if (cmd === 'get_status') return Promise.resolve(status({ listening: false, port_busy: true, error: 'in use' }));
      if (cmd === 'set_activitywatch_port') return Promise.resolve({ ...status({}).activitywatch, port: Number(args?.port) });
      return undefined as unknown as Promise<unknown>;
    });
    render(<I18nProvider><StatusProvider><AwPortBanner /></StatusProvider></I18nProvider>);
    expect(await screen.findByText('Another program uses port 5600: browser site tracking is off')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Use this port' }));
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith('set_activitywatch_port', { port: 5601 }));
    expect(await screen.findByText('The API now listens on port 5601.')).toBeInTheDocument();
  });
});
