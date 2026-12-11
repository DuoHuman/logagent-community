import { useState } from 'react';
import { ChevronLeft, ChevronRight, Download, Plus, Trash2 } from 'lucide-react';
import { api } from '../api/contracts';
import type { CalendarItem, Category, Recurrence, UsagePoint } from '../api/contracts';
import { Button, Dialog, EmptyState, Field, IconButton, Input, PageHeader, ResourceView, Section, Select, Table } from '../components';
import { useResource } from '../hooks/useResource';
import { useI18n } from '../i18n';
import { formatDate, formatDuration } from '../lib/format';
import { catName } from '../lib/category';
import { addDays, isoDate, startOfWeek } from '../lib/time';
import { DayReviewPanel } from './DayReviewPanel';

function errText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

function atTime(date: string, hhmm: string): number {
  const [y, m, d] = date.split('-').map(Number);
  const [h, mi] = hhmm.split(':').map(Number);
  return new Date(y, m - 1, d, h, mi).getTime();
}

function BlockDialog({ date, onClose, onSaved }: { date: string; onClose: () => void; onSaved: () => void }) {
  const { t } = useI18n();
  const cats = useResource(api.listCategories, []);
  const [title, setTitle] = useState('');
  const [day, setDay] = useState(date);
  const [from, setFrom] = useState('09:00');
  const [to, setTo] = useState('10:00');
  const [category, setCategory] = useState('');
  const [recurrence, setRecurrence] = useState<Recurrence>('none');
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const save = async () => {
    const start = atTime(day, from);
    const end = atTime(day, to);
    if (!(end > start)) {
      setError(t('calendar.block.badTime'));
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await api.createPlannedBlock({ title: title.trim(), category_id: category ? Number(category) : null, start_at: start, end_at: end, recurrence });
      onSaved();
      onClose();
    } catch (e) {
      setError(errText(e));
    } finally {
      setBusy(false);
    }
  };

  const catOptions = [{ value: '', label: t('calendar.block.noCategory') }, ...(cats.data ?? []).map((c: Category) => ({ value: String(c.id), label: catName(c, t) }))];
  const recurrences: Recurrence[] = ['none', 'daily', 'weekdays', 'weekly'];

  return (
    <Dialog
      open
      title={t('calendar.block.add')}
      onClose={onClose}
      closeLabel={t('action.close')}
      footer={
        <>
          <Button onClick={onClose}>{t('action.cancel')}</Button>
          <Button variant="primary" disabled={busy || title.trim() === ''} onClick={() => void save()}>{t('action.save')}</Button>
        </>
      }
    >
      <div className="form">
        <Field label={t('col.title')}>{(id) => <Input id={id} value={title} onChange={(e) => setTitle(e.target.value)} maxLength={120} />}</Field>
        <Field label={t('calendar.block.date')}>{(id) => <Input id={id} type="date" value={day} onChange={(e) => setDay(e.target.value)} />}</Field>
        <div className="form-row">
          <Field label={t('calendar.block.from')}>{(id) => <Input id={id} type="time" value={from} onChange={(e) => setFrom(e.target.value)} />}</Field>
          <Field label={t('calendar.block.to')}>{(id) => <Input id={id} type="time" value={to} onChange={(e) => setTo(e.target.value)} />}</Field>
        </div>
        <Field label={t('col.category')}>{(id) => <Select id={id} value={category} onChange={setCategory} options={catOptions} />}</Field>
        <Field label={t('calendar.block.repeat')}>
          {(id) => <Select<Recurrence> id={id} value={recurrence} onChange={setRecurrence} options={recurrences.map((r) => ({ value: r, label: t(`recurrence.${r}`) }))} />}
        </Field>
        {error && <p className="form-error" role="alert">{error}</p>}
      </div>
    </Dialog>
  );
}

function ImportDialog({ onClose, onSaved }: { onClose: () => void; onSaved: () => void }) {
  const { t } = useI18n();
  const [location, setLocation] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      const src = await api.importIcs(location.trim());
      if (src.last_error) setError(src.last_error);
      else {
        onSaved();
        onClose();
      }
    } catch (e) {
      setError(errText(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog
      open
      title={t('calendar.import')}
      onClose={onClose}
      closeLabel={t('action.close')}
      footer={
        <>
          <Button onClick={onClose}>{t('action.cancel')}</Button>
          <Button variant="primary" disabled={busy || location.trim() === ''} onClick={() => void save()}>
            {busy ? t('calendar.importing') : t('calendar.import.do')}
          </Button>
        </>
      }
    >
      <div className="form form-wide">
        <Field label={t('calendar.import.location')} hint={t('calendar.import.hint')}>
          {(id, hintId) => <Input id={id} aria-describedby={hintId} value={location} onChange={(e) => setLocation(e.target.value)} placeholder="https://… .ics" />}
        </Field>
        {error && <p className="form-error" role="alert">{error}</p>}
      </div>
    </Dialog>
  );
}

function Sources({ version, onChanged }: { version: number; onChanged: () => void }) {
  const { t, locale } = useI18n();
  const res = useResource(api.listIcsSources, [version]);
  const remove = async (id: number) => {
    if (!window.confirm(t('calendar.sources.deleteConfirm'))) return;
    try {
      await api.deleteIcsSource(id);
    } finally {
      onChanged();
    }
  };
  return (
    <ResourceView resource={res} compact>
      {(rows) => (
        <Table
          caption={t('calendar.sources')}
          rows={rows}
          rowKey={(s) => s.id}
          dense
          empty={<EmptyState compact title={t('calendar.sources.empty')}>{t('calendar.import.hint')}</EmptyState>}
          columns={[
            { key: 'name', header: t('col.name'), render: (s) => <span className="cell-ellipsis" title={s.location}>{s.name ?? s.location}</span> },
            { key: 'events', header: t('calendar.sources.events'), width: '90px', align: 'right', render: (s) => s.event_count },
            {
              key: 'state',
              header: t('col.state'),
              width: '180px',
              render: (s) =>
                s.last_error ? <span className="form-error">{s.last_error}</span> : s.imported_at ? formatDate(s.imported_at, locale) : '—',
            },
            {
              key: 'act',
              header: <span className="visually-hidden">{t('col.actions')}</span>,
              width: '44px',
              align: 'right',
              render: (s) => <IconButton label={t('calendar.sources.delete', { name: s.name ?? s.location })} icon={<Trash2 size={14} />} onClick={() => void remove(s.id)} />,
            },
          ]}
        />
      )}
    </ResourceView>
  );
}

interface MonthData {
  points: UsagePoint[];
  items: CalendarItem[];
}

function MonthGrid({ year, month, data, selected, onSelect }: { year: number; month: number; data: MonthData; selected: string; onSelect: (d: string) => void }) {
  const { t, locale } = useI18n();
  const byDate = new Map(data.points.map((p) => [p.period, p]));
  const itemsByDate = new Map<string, number>();
  for (const i of data.items) {
    const k = isoDate(new Date(i.start));
    itemsByDate.set(k, (itemsByDate.get(k) ?? 0) + 1);
  }
  const first = new Date(year, month - 1, 1);
  const gridStart = startOfWeek(first);
  const cells = Array.from({ length: 42 }, (_, i) => addDays(gridStart, i));
  const weekdays = cells.slice(0, 7).map((d) => formatDate(d.getTime(), locale, { weekday: 'short' }));
  const today = isoDate(new Date());
  return (
    <div className="month" role="grid" aria-label={formatDate(first.getTime(), locale, { month: 'long', year: 'numeric' })}>
      <div className="month-row" role="row">
        {weekdays.map((w) => (
          <div key={w} role="columnheader" className="month-wd">{w}</div>
        ))}
      </div>
      {[0, 1, 2, 3, 4, 5].map((row) => (
        <div key={row} className="month-row" role="row">
          {cells.slice(row * 7, row * 7 + 7).map((d) => {
            const iso = isoDate(d);
            const info = byDate.get(iso);
            const items = itemsByDate.get(iso) ?? 0;
            const inMonth = d.getMonth() === month - 1;
            const productiveShare = info && info.active_ms > 0 ? info.productive_ms / info.active_ms : 0;
            return (
              <div key={iso} role="gridcell" aria-selected={iso === selected}>
                <button
                  type="button"
                  className={`month-cell${inMonth ? '' : ' is-out'}${iso === selected ? ' is-selected' : ''}${iso === today ? ' is-today' : ''}`}
                  onClick={() => onSelect(iso)}
                  aria-label={[
                    formatDate(d.getTime(), locale),
                    info && info.active_ms > 0 ? formatDuration(info.active_ms, t) : '',
                    items ? t('calendar.itemsCount', { n: items }) : '',
                  ].filter(Boolean).join(', ')}
                >
                  <span className="month-day">
                    {d.getDate()}
                    {items > 0 && <span className="month-dot" aria-hidden="true" />}
                  </span>
                  {info && info.active_ms > 0 && (
                    <>
                      <span className="month-time">{formatDuration(info.active_ms, t)}</span>
                      <span className="month-bar" aria-hidden="true">
                        <span style={{ width: `${Math.round(productiveShare * 100)}%`, background: 'var(--label-productive)' }} />
                      </span>
                    </>
                  )}
                </button>
              </div>
            );
          })}
        </div>
      ))}
    </div>
  );
}

export function Calendar() {
  const { t, locale } = useI18n();
  const now = new Date();
  const [ym, setYm] = useState({ year: now.getFullYear(), month: now.getMonth() + 1 });
  const [selected, setSelected] = useState(isoDate(now));
  const [version, setVersion] = useState(0);
  const [dialog, setDialog] = useState<'block' | 'import' | null>(null);
  const bump = () => setVersion((v) => v + 1);

  const first = new Date(ym.year, ym.month - 1, 1);
  const last = new Date(ym.year, ym.month, 0);
  const gridStart = startOfWeek(first);
  const gridEnd = addDays(gridStart, 42);
  const res = useResource<MonthData>(
    async () => {
      const [points, items] = await Promise.all([
        api.getUsageSeries(isoDate(first), isoDate(last), 'day'),
        api.getCalendarItems(gridStart.getTime(), gridEnd.getTime()),
      ]);
      return { points, items };
    },
    [ym.year, ym.month, version],
  );
  const shift = (n: number) =>
    setYm(({ year, month }) => {
      const d = new Date(year, month - 1 + n, 1);
      return { year: d.getFullYear(), month: d.getMonth() + 1 };
    });
  const isCurrent = ym.year === now.getFullYear() && ym.month === now.getMonth() + 1;

  return (
    <div className="page">
      <PageHeader
        title={t('nav.calendar')}
        subtitle={formatDate(first.getTime(), locale, { month: 'long', year: 'numeric' })}
        actions={
          <div className="toolbar">
            <Button size="sm" icon={<Plus size={14} />} onClick={() => setDialog('block')}>{t('calendar.block.add')}</Button>
            <Button size="sm" icon={<Download size={14} />} onClick={() => setDialog('import')}>{t('calendar.import')}</Button>
            <IconButton label={t('action.previous')} icon={<ChevronLeft size={16} />} onClick={() => shift(-1)} />
            <Button size="sm" disabled={isCurrent} onClick={() => setYm({ year: now.getFullYear(), month: now.getMonth() + 1 })}>{t('period.thisMonth')}</Button>
            <IconButton label={t('action.next')} icon={<ChevronRight size={16} />} onClick={() => shift(1)} />
          </div>
        }
      />
      <ResourceView resource={res} unavailableText={t('calendar.unavailable')}>
        {(data) => (
          <>
            <div className="split">
              <Section
                title={t('calendar.month')}
                actions={
                  <div className="legend">
                    <span className="legend-item"><span className="swatch" style={{ background: 'var(--label-productive)' }} />{t('calendar.legend.productive')}</span>
                    <span className="legend-item"><span className="month-dot" />{t('calendar.legend.items')}</span>
                  </div>
                }
              >
                <MonthGrid year={ym.year} month={ym.month} data={data} selected={selected} onSelect={setSelected} />
              </Section>
              <DayReviewPanel key={`${selected}-${version}`} date={selected} onCalendarChanged={bump} />
            </div>
            <Section title={t('calendar.sources')}>
              <Sources version={version} onChanged={bump} />
            </Section>
          </>
        )}
      </ResourceView>
      {dialog === 'block' && <BlockDialog date={selected} onClose={() => setDialog(null)} onSaved={bump} />}
      {dialog === 'import' && <ImportDialog onClose={() => setDialog(null)} onSaved={bump} />}
    </div>
  );
}
