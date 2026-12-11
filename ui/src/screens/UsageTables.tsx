// Tables of time by application, website and category, shared by Home and
// Analytics.

import { BarCell, EmptyState, Swatch, Table } from '../components';
import type { AppUsage, CategoryUsage, DomainUsage } from '../api/types';
import { useT } from '../i18n';
import { categoryName, safeColor } from '../lib/category';
import { formatDuration, percent } from '../lib/format';
import { AssignButton } from './CategoryAssign';

interface Common {
  total: number;
  limit?: number;
}

function Empty() {
  const t = useT();
  return <EmptyState compact title={t('state.noData.title')}>{t('state.noData.text')}</EmptyState>;
}

export function AppsTable({ rows, total, limit }: Common & { rows: AppUsage[] }) {
  const t = useT();
  const list = limit ? rows.slice(0, limit) : rows;
  const max = list[0]?.duration_ms ?? 0;
  return (
    <Table
      caption={t('usage.apps')}
      rows={list}
      rowKey={(r) => r.app}
      empty={<Empty />}
      columns={[
        { key: 'app', header: t('col.app'), render: (r) => <AssignButton target={{ kind: 'app', key: r.app, categoryId: r.category_id }} /> },
        { key: 'time', header: t('col.time'), width: '45%', render: (r) => <BarCell value={r.duration_ms} max={max} label={formatDuration(r.duration_ms, t)} /> },
        { key: 'share', header: t('col.share'), width: '64px', align: 'right', render: (r) => `${percent(r.duration_ms, total)}%` },
      ]}
    />
  );
}

export function DomainsTable({ rows, total, limit, emptyText }: Common & { rows: DomainUsage[]; emptyText?: string }) {
  const t = useT();
  const list = limit ? rows.slice(0, limit) : rows;
  const max = list[0]?.duration_ms ?? 0;
  return (
    <Table
      caption={t('usage.domains')}
      rows={list}
      rowKey={(r) => r.domain}
      empty={<EmptyState compact title={t('usage.noDomains.title')}>{emptyText ?? t('usage.noDomains.text')}</EmptyState>}
      columns={[
        { key: 'domain', header: t('col.domain'), render: (r) => <AssignButton target={{ kind: 'domain', key: r.domain, categoryId: r.category_id }} /> },
        { key: 'time', header: t('col.time'), width: '45%', render: (r) => <BarCell value={r.duration_ms} max={max} label={formatDuration(r.duration_ms, t)} /> },
        { key: 'share', header: t('col.share'), width: '64px', align: 'right', render: (r) => `${percent(r.duration_ms, total)}%` },
      ]}
    />
  );
}

export function CategoriesTable({ rows, total, limit }: Common & { rows: CategoryUsage[] }) {
  const t = useT();
  const list = limit ? rows.slice(0, limit) : rows;
  const max = list[0]?.duration_ms ?? 0;
  return (
    <Table
      caption={t('usage.categories')}
      rows={list}
      rowKey={(r) => String(r.category_id)}
      empty={<Empty />}
      columns={[
        { key: 'cat', header: t('col.category'), render: (r) => <Swatch color={safeColor(r.color)} label={categoryName(r, t)} /> },
        {
          key: 'time',
          header: t('col.time'),
          width: '45%',
          render: (r) => <BarCell value={r.duration_ms} max={max} color={safeColor(r.color)} label={formatDuration(r.duration_ms, t)} />,
        },
        { key: 'share', header: t('col.share'), width: '64px', align: 'right', render: (r) => `${percent(r.duration_ms, total)}%` },
      ]}
    />
  );
}
