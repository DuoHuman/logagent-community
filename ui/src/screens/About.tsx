import type { ReactNode } from 'react';
import { PageHeader, Section } from '../components';
import { useI18n } from '../i18n';
import { openExternal } from '../lib/links';

export const SOURCE_URL = 'https://github.com/DuoHuman/logagent-community';
export const RELEASES_URL = `${SOURCE_URL}/releases`;
export const ISSUES_URL = `${SOURCE_URL}/issues/new/choose`;
export const LICENSE_URL = `${SOURCE_URL}/blob/main/LICENSE`;
export const PRO_URL = 'https://duohuman.ai';

/** A link that opens in the system browser (the app window never navigates). */
export function ExternalLink({ href, children }: { href: string; children: ReactNode }) {
  return (
    <a
      href={href}
      target="_blank"
      rel="noopener noreferrer"
      onClick={(e) => {
        e.preventDefault();
        void openExternal(href).catch(() => undefined);
      }}
    >
      {children}
    </a>
  );
}

export function About() {
  const { t } = useI18n();
  return (
    <div className="page page-narrow">
      <PageHeader title={t('nav.about')} />
      <Section title={t('app.name')}>
        <dl className="kv">
          <dt>{t('about.version')}</dt>
          <dd className="mono">{__APP_VERSION__}</dd>
        </dl>
        <ul className="link-list">
          <li><ExternalLink href={SOURCE_URL}>{t('about.link.source')}</ExternalLink></li>
          <li><ExternalLink href={RELEASES_URL}>{t('about.link.releases')}</ExternalLink></li>
          <li><ExternalLink href={ISSUES_URL}>{t('about.link.issues')}</ExternalLink></li>
          <li><ExternalLink href={LICENSE_URL}>{t('about.link.license')}</ExternalLink></li>
          <li><ExternalLink href={PRO_URL}>{t('about.link.pro')}</ExternalLink></li>
        </ul>
        <p className="prose">{t('about.description')}</p>
      </Section>
      <Section title={t('about.legal.title')}>
        <p className="prose">{t('about.legal.p1')}</p>
        <p className="prose">{t('about.legal.p2')}</p>
        <p className="prose muted">{t('about.legal.p3')}</p>
      </Section>
      <Section title={t('about.pro.title')}>
        <p className="prose">{t('about.pro.text')}</p>
        <p className="mono">
          <ExternalLink href={PRO_URL}>{PRO_URL.replace('https://', '')}</ExternalLink>
        </p>
      </Section>
    </div>
  );
}
