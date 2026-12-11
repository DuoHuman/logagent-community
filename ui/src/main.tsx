import React from 'react';
import ReactDOM from 'react-dom/client';
// Inter, the interface font (OFL-1.1, see CREDITS.md), bundled for offline use.
import '@fontsource/inter/400.css';
import '@fontsource/inter/500.css';
import '@fontsource/inter/600.css';
import '@fontsource/inter/700.css';
import './theme/tokens.css';
import './theme/base.css';
import './components/components.css';
import './shell/shell.css';
import './screens/screens.css';
import { App } from './App';
import { I18nProvider } from './i18n';
import { ThemeProvider } from './theme/theme';

ReactDOM.createRoot(document.getElementById('root') as HTMLElement).render(
  <React.StrictMode>
    <ThemeProvider>
      <I18nProvider>
        <App />
      </I18nProvider>
    </ThemeProvider>
  </React.StrictMode>,
);
