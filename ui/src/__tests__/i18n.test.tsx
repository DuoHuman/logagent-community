import { act, render, screen } from '@testing-library/react';
import { DICTS, I18nProvider, translate, useI18n } from '../i18n';

function Probe() {
  const { t, setPref, lang } = useI18n();
  return (
    <div>
      <span data-testid="label">{t('nav.settings')}</span>
      <span data-testid="lang">{lang}</span>
      <button onClick={() => setPref('ru')}>ru</button>
      <button onClick={() => setPref('en')}>en</button>
      <button onClick={() => setPref('system')}>system</button>
    </div>
  );
}

function setNavigatorLanguages(langs: string[]) {
  Object.defineProperty(window.navigator, 'languages', { value: langs, configurable: true });
}

describe('i18n', () => {
  afterEach(() => setNavigatorLanguages(['en-US']));

  it('every language has the same keys', () => {
    expect(Object.keys(DICTS.ru).sort()).toEqual(Object.keys(DICTS.en).sort());
  });

  it('interpolates variables and falls back to the key', () => {
    expect(translate('en', 'status.recordingApp', { app: 'code.exe' })).toBe('Recording: code.exe');
    expect(translate('ru', 'no.such.key')).toBe('no.such.key');
  });

  it('follows the system language by default', () => {
    setNavigatorLanguages(['ru-RU', 'en']);
    render(<I18nProvider><Probe /></I18nProvider>);
    expect(screen.getByTestId('label')).toHaveTextContent('Настройки');
    expect(document.documentElement.lang).toBe('ru');
  });

  it('switches language on override and remembers it', () => {
    setNavigatorLanguages(['en-US']);
    const { unmount } = render(<I18nProvider><Probe /></I18nProvider>);
    expect(screen.getByTestId('label')).toHaveTextContent('Settings');
    act(() => screen.getByText('ru').click());
    expect(screen.getByTestId('label')).toHaveTextContent('Настройки');
    unmount();
    render(<I18nProvider><Probe /></I18nProvider>);
    expect(screen.getByTestId('lang')).toHaveTextContent('ru');
    act(() => screen.getByText('system').click());
    expect(screen.getByTestId('lang')).toHaveTextContent('en');
  });
});
