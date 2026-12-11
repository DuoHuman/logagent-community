import { useState } from 'react';
import { Pencil, Plus, Trash2 } from 'lucide-react';
import { api } from '../api/contracts';
import type { Category, CategoryLabel, CategoryRule, RuleType, UncategorizedItem } from '../api/contracts';
import { Badge, Button, Dialog, EmptyState, Field, IconButton, Input, PageHeader, ResourceView, Section, Select, Swatch, Table } from '../components';
import { useResource } from '../hooks/useResource';
import { useI18n } from '../i18n';
import { catName, safeColor } from '../lib/category';
import { formatDuration } from '../lib/format';
import { addDays, startOfDay } from '../lib/time';
import { AssignButton } from './CategoryAssign';

const LABEL_TONE: Record<CategoryLabel, 'success' | 'neutral' | 'warning'> = {
  productive: 'success',
  neutral: 'neutral',
  distractive: 'warning',
};
const LABELS: CategoryLabel[] = ['productive', 'neutral', 'distractive'];
const RULE_TYPES: RuleType[] = ['app', 'exe', 'window_title', 'domain'];

function errText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

/** Create (cat = null) or edit a category. */
function CategoryDialog({ cat, onClose, onSaved }: { cat: Category | null; onClose: () => void; onSaved: () => void }) {
  const { t } = useI18n();
  // A starter category shows its name in the UI language; it is sent only
  // when the user changed it, so editing the colour keeps the stored name.
  const shownName = cat ? catName(cat, t) : '';
  const [name, setName] = useState(shownName);
  const [color, setColor] = useState(cat?.color ?? '#3B82F6');
  const [label, setLabel] = useState<CategoryLabel>(cat?.label ?? 'neutral');
  const [description, setDescription] = useState(cat?.description ?? '');
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      if (cat) {
        const renamed = name.trim() !== shownName;
        await api.updateCategory(cat.id, { ...(renamed ? { name: name.trim() } : {}), color, label, description });
      }
      else await api.createCategory(name.trim(), color, label, description || null);
      onSaved();
      onClose();
    } catch (e) {
      setError(errText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open
      title={cat ? t('categories.edit') : t('categories.add')}
      onClose={onClose}
      closeLabel={t('action.close')}
      footer={
        <>
          <Button onClick={onClose}>{t('action.cancel')}</Button>
          <Button variant="primary" disabled={busy || name.trim() === ''} onClick={() => void save()}>{t('action.save')}</Button>
        </>
      }
    >
      <div className="form">
        <Field label={t('col.name')}>{(id) => <Input id={id} value={name} onChange={(e) => setName(e.target.value)} maxLength={60} />}</Field>
        <Field label={t('col.color')}>{(id) => <input id={id} type="color" className="color-input" value={color} onChange={(e) => setColor(e.target.value)} />}</Field>
        <Field label={t('col.label')}>
          {(id) => <Select<CategoryLabel> id={id} value={label} onChange={setLabel} options={LABELS.map((l) => ({ value: l, label: t(`label.${l}`) }))} />}
        </Field>
        <Field label={t('col.description')}>{(id) => <Input id={id} value={description} onChange={(e) => setDescription(e.target.value)} maxLength={200} />}</Field>
        {error && <p className="form-error" role="alert">{error}</p>}
      </div>
    </Dialog>
  );
}

function RuleDialog({ cats, initialCategory, onClose, onSaved }: { cats: Category[]; initialCategory: number; onClose: () => void; onSaved: (n: number) => void }) {
  const { t } = useI18n();
  const [categoryId, setCategoryId] = useState(String(initialCategory));
  const [ruleType, setRuleType] = useState<RuleType>('app');
  const [pattern, setPattern] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      const r = await api.createCategoryRule(Number(categoryId), ruleType, pattern.trim());
      onSaved(r.reclassified);
      onClose();
    } catch (e) {
      setError(errText(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open
      title={t('categories.addRule')}
      onClose={onClose}
      closeLabel={t('action.close')}
      footer={
        <>
          <Button onClick={onClose}>{t('action.cancel')}</Button>
          <Button variant="primary" disabled={busy || pattern.trim() === ''} onClick={() => void save()}>{t('action.save')}</Button>
        </>
      }
    >
      <div className="form">
        <Field label={t('col.ruleType')}>
          {(id) => <Select<RuleType> id={id} value={ruleType} onChange={setRuleType} options={RULE_TYPES.map((r) => ({ value: r, label: t(`rule.${r}`) }))} />}
        </Field>
        <Field label={t('col.pattern')} hint={t(`rule.${ruleType}.hint`)}>
          {(id, hintId) => <Input id={id} aria-describedby={hintId} value={pattern} onChange={(e) => setPattern(e.target.value)} />}
        </Field>
        <Field label={t('col.category')}>
          {(id) => <Select id={id} value={categoryId} onChange={setCategoryId} options={cats.map((c) => ({ value: String(c.id), label: catName(c, t) }))} />}
        </Field>
        {error && <p className="form-error" role="alert">{error}</p>}
      </div>
    </Dialog>
  );
}

function UncategorizedTable({ cats, onAssigned }: { cats: Category[]; onAssigned: (n: number) => void }) {
  const { t } = useI18n();
  const today = startOfDay(new Date());
  const start = addDays(today, -6).getTime();
  const end = addDays(today, 1).getTime();
  const res = useResource(() => api.listUncategorized(start, end), [start]);
  const [error, setError] = useState<string | null>(null);

  const assign = async (item: UncategorizedItem, categoryId: string) => {
    if (!categoryId) return;
    setError(null);
    try {
      const r = await api.assignCategory(item.kind, item.key, Number(categoryId));
      onAssigned(r.reclassified);
      res.reload();
    } catch (e) {
      setError(errText(e));
    }
  };

  return (
    <ResourceView resource={res} compact>
      {(items) => (
        <>
          <Table
            caption={t('categories.uncategorized')}
            rows={items}
            rowKey={(i) => `${i.kind}-${i.key}`}
            dense
            empty={<EmptyState compact title={t('categories.uncategorized.empty')} />}
            columns={[
              { key: 'name', header: t('col.name'), render: (i) => <AssignButton target={{ kind: i.kind, key: i.display, categoryId: null }} /> },
              { key: 'kind', header: t('col.ruleType'), width: '110px', render: (i) => t(`rule.${i.kind}`) },
              { key: 'time', header: t('col.time'), width: '100px', align: 'right', render: (i) => formatDuration(i.duration_ms, t) },
              {
                key: 'assign',
                header: t('categories.assign'),
                width: '200px',
                render: (i) => (
                  <Select
                    aria-label={t('categories.assignTo', { name: i.display })}
                    value=""
                    onChange={(v) => void assign(i, v)}
                    options={[{ value: '', label: t('categories.choose') }, ...cats.map((c) => ({ value: String(c.id), label: catName(c, t) }))]}
                  />
                ),
              },
            ]}
          />
          {error && <p className="form-error" role="alert">{error}</p>}
        </>
      )}
    </ResourceView>
  );
}

export function Categories() {
  const { t } = useI18n();
  const cats = useResource(api.listCategories, []);
  const [filter, setFilter] = useState<string>('all');
  const rules = useResource(() => api.listCategoryRules(filter === 'all' ? null : Number(filter)), [filter]);
  const [editing, setEditing] = useState<Category | null | 'new'>(null);
  const [addingRule, setAddingRule] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const changed = (reclassified?: number) => {
    cats.reload();
    rules.reload();
    setNotice(reclassified !== undefined ? t('categories.reclassified', { n: reclassified }) : null);
  };

  const run = async (fn: () => Promise<number | undefined>) => {
    setError(null);
    try {
      changed(await fn());
    } catch (e) {
      setError(errText(e));
    }
  };

  const removeCategory = (c: Category) => {
    if (window.confirm(t('categories.deleteConfirm', { name: catName(c, t) }))) void run(() => api.deleteCategory(c.id));
  };
  const toggleRule = (r: CategoryRule, active: boolean) =>
    void run(async () => (await api.updateCategoryRule(r.id, { is_active: active })).reclassified);
  const removeRule = (r: CategoryRule) => {
    if (window.confirm(t('categories.deleteRuleConfirm', { pattern: r.pattern })))
      void run(async () => (await api.deleteCategoryRule(r.id)).reclassified);
  };

  return (
    <div className="page">
      <PageHeader
        title={t('nav.categories')}
        subtitle={t('categories.subtitle')}
        actions={
          <Button variant="primary" size="sm" icon={<Plus size={14} />} disabled={cats.status !== 'ready'} onClick={() => setEditing('new')}>
            {t('categories.add')}
          </Button>
        }
      />
      {(notice || error) && (
        <p className={error ? 'form-error' : 'notice'} role={error ? 'alert' : 'status'}>{error ?? notice}</p>
      )}
      <ResourceView resource={cats} unavailableText={t('categories.unavailable')}>
        {(list: Category[]) => {
          const byId = new Map(list.map((c) => [c.id, c]));
          return (
            <>
              <Section title={t('categories.list')}>
                <Table
                  caption={t('categories.list')}
                  rows={list}
                  rowKey={(c) => c.id}
                  columns={[
                    { key: 'name', header: t('col.category'), render: (c) => <Swatch color={safeColor(c.color)} label={catName(c, t)} /> },
                    { key: 'desc', header: t('col.description'), render: (c) => <span className="muted cell-ellipsis">{c.description ?? ''}</span> },
                    { key: 'label', header: t('col.label'), width: '130px', render: (c) => <Badge tone={LABEL_TONE[c.label]}>{t(`label.${c.label}`)}</Badge> },
                    { key: 'rules', header: t('col.rules'), width: '70px', align: 'right', render: (c) => c.rule_count },
                    {
                      key: 'act',
                      header: <span className="visually-hidden">{t('col.actions')}</span>,
                      width: '76px',
                      align: 'right',
                      render: (c) => (
                        <div className="row-actions">
                          <IconButton label={t('categories.editNamed', { name: catName(c, t) })} icon={<Pencil size={14} />} onClick={() => setEditing(c)} />
                          {!c.is_starter && <IconButton label={t('categories.deleteNamed', { name: catName(c, t) })} icon={<Trash2 size={14} />} onClick={() => removeCategory(c)} />}
                        </div>
                      ),
                    },
                  ]}
                />
              </Section>
              <Section
                title={t('categories.rules')}
                actions={
                  <>
                    <Select
                      aria-label={t('categories.filter')}
                      value={filter}
                      onChange={setFilter}
                      options={[{ value: 'all', label: t('categories.filter.all') }, ...list.map((c) => ({ value: String(c.id), label: catName(c, t) }))]}
                    />
                    <Button size="sm" icon={<Plus size={14} />} onClick={() => setAddingRule(true)}>{t('categories.addRule')}</Button>
                  </>
                }
              >
                <ResourceView resource={rules} compact>
                  {(rs) => (
                    <Table
                      caption={t('categories.rules')}
                      rows={rs}
                      rowKey={(r) => r.id}
                      dense
                      empty={<EmptyState compact title={t('categories.rules.empty')} />}
                      columns={[
                        { key: 'type', header: t('col.ruleType'), width: '130px', render: (r) => t(`rule.${r.rule_type}`) },
                        { key: 'pattern', header: t('col.pattern'), render: (r) => <span className="mono cell-ellipsis">{r.pattern}</span> },
                        {
                          key: 'cat',
                          header: t('col.category'),
                          render: (r) => {
                            const c = byId.get(r.category_id);
                            return c ? <Swatch color={safeColor(c.color)} label={catName(c, t)} /> : r.category_id;
                          },
                        },
                        { key: 'src', header: t('col.source'), width: '100px', render: (r) => (r.is_starter ? t('rule.starter') : t('rule.own')) },
                        {
                          key: 'on',
                          header: t('col.state'),
                          width: '70px',
                          render: (r) => (
                            <input
                              type="checkbox"
                              role="switch"
                              className="toggle"
                              aria-label={t('categories.ruleActive', { pattern: r.pattern })}
                              checked={r.is_active}
                              onChange={(e) => toggleRule(r, e.target.checked)}
                            />
                          ),
                        },
                        {
                          key: 'act',
                          header: <span className="visually-hidden">{t('col.actions')}</span>,
                          width: '44px',
                          align: 'right',
                          render: (r) => <IconButton label={t('categories.deleteRuleNamed', { pattern: r.pattern })} icon={<Trash2 size={14} />} onClick={() => removeRule(r)} />,
                        },
                      ]}
                    />
                  )}
                </ResourceView>
              </Section>
              <Section title={t('categories.uncategorized')}>
                <UncategorizedTable cats={list} onAssigned={(n) => changed(n)} />
              </Section>
              {editing !== null && <CategoryDialog cat={editing === 'new' ? null : editing} onClose={() => setEditing(null)} onSaved={() => changed()} />}
              {addingRule && list.length > 0 && (
                <RuleDialog cats={list} initialCategory={filter === 'all' ? list[0].id : Number(filter)} onClose={() => setAddingRule(false)} onSaved={(n) => changed(n)} />
              )}
            </>
          );
        }}
      </ResourceView>
    </div>
  );
}
