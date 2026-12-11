import { act, render, screen } from '@testing-library/react';
import { ThemeProvider, useTheme } from '../theme/theme';
import { setSystemDark } from '../test/setup';

function Probe() {
  const { theme, setPref } = useTheme();
  return (
    <div>
      <span data-testid="theme">{theme}</span>
      <button onClick={() => setPref('dark')}>dark</button>
      <button onClick={() => setPref('light')}>light</button>
      <button onClick={() => setPref('system')}>system</button>
    </div>
  );
}

describe('theme', () => {
  it('follows the system and reacts to its changes', () => {
    setSystemDark(true);
    render(<ThemeProvider><Probe /></ThemeProvider>);
    expect(document.documentElement.dataset.theme).toBe('dark');
    act(() => setSystemDark(false));
    expect(document.documentElement.dataset.theme).toBe('light');
  });

  it('a manual choice overrides the system and is remembered', () => {
    setSystemDark(false);
    const { unmount } = render(<ThemeProvider><Probe /></ThemeProvider>);
    act(() => screen.getByText('dark').click());
    expect(document.documentElement.dataset.theme).toBe('dark');
    act(() => setSystemDark(false));
    expect(screen.getByTestId('theme')).toHaveTextContent('dark');
    unmount();
    render(<ThemeProvider><Probe /></ThemeProvider>);
    expect(document.documentElement.dataset.theme).toBe('dark');
    act(() => screen.getByText('system').click());
    expect(document.documentElement.dataset.theme).toBe('light');
  });

  it('survives storage that throws', () => {
    const spy = vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('blocked');
    });
    const set = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('blocked');
    });
    render(<ThemeProvider><Probe /></ThemeProvider>);
    act(() => screen.getByText('dark').click());
    expect(document.documentElement.dataset.theme).toBe('dark');
    spy.mockRestore();
    set.mockRestore();
  });
});
