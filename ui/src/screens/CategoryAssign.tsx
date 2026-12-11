// Click an application or a website anywhere it is listed: a dialog shows
// its time today and current category, and lets the user pick another
// one. Saving calls assign_category, which creates or replaces the user's
// rule and re-categorizes the history; then every screen reloads.

import { createContext, useCallback, useContext, useEffect, useMemo, useState } from 'react';
import type { ReactNode } from 'react';
import { getBasicUsage } from '../api/commands';
import { api } from '../api/contracts';
import type { Category } from '../api/contracts';
import type { BasicUsage } from '../api/types';
import { Badge, Button, Dialog, Segmented, Swatch } from '../components';
import { useI18n } from '../i18n';
import { notifyDataChanged } from '../lib/dataChanged';
import { safeColor } from '../lib/category';
import { formatDuration } from '../lib/format';
import { dayRange } from '../lib/time';

export type AssignKind = 'app' | 'domain';

export interface AssignTarget {
  kind: AssignKind;
  /** App name as recorded (e.g. "chrome.exe") or domain; the backend
   *  normalizes it into the rule pattern. */
  key: string;
  /** Shown instead of the key when given. */
  display?: string;
  /** A second subject for the same row, e.g. the browser of a website
   *  session; the dialog lets the user switch to it. */
  alt?: AssignTarget;
  /** Category the row shows, used when today has no time for it. */
  categoryId?: number | null;
}

type Open = (target: AssignTarget) => void;
const Ctx = createContext<Open | null>(null);

/** Opens the category dialog; a no-op outside the provider. */
export function useAssignCategory(): Open {
  return useContext(Ctx) ?? (() => undefined);
}

function errText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

function todayFor(u: BasicUsage | null, t: AssignTarget): { ms: number; cat: number | null | undefined } {
  if (!u) return { ms: 0, cat: undefined };
  const k = t.key.trim().toLowerCase();
  if (t.kind === 'app') {
    const row = u.by_app.find((a) => a.app.toLowerCase() === k);
    return { ms: row?.duration_ms ?? 0, cat: row?.category_id };
  }
  const row = u.by_domain.find((d) => d.domain.toLowerCase() === k);
  return { ms: row?.duration_ms ?? 0, cat: row?.category_id };
}

export function CategoryAssignDialog({ target, onClose, onSaved }: { target: AssignTarget; onClose: () => void; onSaved: (reclassified: number) => void }) {
  const { t } = useI18n();
  const [subject, setSubject] = useState<AssignTarget>(target);
  const [cats, setCats] = useState<Category[] | null>(null);
  const [usage, setUsage] = useState<BasicUsage | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [picked, setPicked] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    const r = dayRange(new Date());
    api
      .listCategories()
      .then((c) => alive && setCats(c))
      .catch((e: unknown) => alive && setLoadError(errText(e)));
    getBasicUsage(r.start, r.end)
      .then((u) => alive && setUsage(u))
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, []);

  const today = todayFor(usage, subject);
  const currentId = today.cat !== undefined ? today.cat : subject === target ? target.categoryId ?? null : null;
  const current = cats?.find((c) => c.id === currentId) ?? null;
  const name = subject.display ?? subject.key;

  useEffect(() => {
    setPicked(null);
    setError(null);
  }, [subject]);

  const save = async () => {
    if (picked === null) return;
    setBusy(true);
    setError(null);
    try {
      const r = await api.assignCategory(subject.kind, subject.key, picked);
      onSaved(r.reclassified);
      onClose();
    } catch (e) {
      setError(errText(e));
    } finally {
      setBusy(false);
    }
  };

  const choice = picked ?? currentId;
  return (
    <Dialog
      open
      title={t('assign.title')}
      onClose={onClose}
      closeLabel={t('action.close')}
      footer={
        <>
          <Button onClick={onClose}>{t('action.cancel')}</Button>
          <Button variant="primary" disabled={busy || picked === null || picked === currentId} onClick={() => void save()}>
            {t('action.save')}
          </Button>
        </>
      }
    >
      <div className="assign">
        {target.alt && (
          <Segmented
            label={t('assign.subject')}
            value={subject === target ? 'main' : 'alt'}
            onChange={(v) => setSubject(v === 'main' ? target : target.alt!)}
            items={[
              { key: 'main', label: t(`assign.kind.${target.kind}`) },
              { key: 'alt', label: t(`assign.kind.${target.alt.kind}`) },
            ]}
          />
        )}
        <dl className="kv">
          <dt>{t(`assign.kind.${subject.kind}`)}</dt>
          <dd className="fw-medium break-all" data-testid="assign-name">{name}</dd>
          <dt>{t('assign.today')}</dt>
          <dd className="tabular">{usage ? formatDuration(today.ms, t) : '…'}</dd>
          <dt>{t('assign.current')}</dt>
          <dd>{current ? <Swatch color={safeColor(current.color)} label={current.name} /> : <span className="muted">{t('category.uncategorized')}</span>}</dd>
        </dl>
        {loadError ? (
          <p className="form-error" role="alert">{loadError}</p>
        ) : !cats ? (
          <p className="muted">{t('state.loading')}</p>
        ) : (
          <fieldset className="assign-picker">
            <legend className="field-label">{t('assign.pick')}</legend>
            <div className="assign-list" role="radiogroup" aria-label={t('assign.pick')}>
              {cats.map((c) => (
                <label key={c.id} className={`assign-option${choice === c.id ? ' is-selected' : ''}`}>
                  <input type="radio" name="assign-category" value={c.id} checked={choice === c.id} onChange={() => setPicked(c.id)} />
                  <Swatch color={safeColor(c.color)} label={c.name} />
                  <Badge tone={c.label === 'productive' ? 'success' : c.label === 'distractive' ? 'warning' : 'neutral'}>{t(`label.${c.label}`)}</Badge>
                </label>
              ))}
            </div>
          </fieldset>
        )}
        <p className="field-hint">{t(`assign.hint.${subject.kind}`)}</p>
        {error && <p className="form-error" role="alert">{error}</p>}
      </div>
    </Dialog>
  );
}

export function CategoryAssignProvider({ children }: { children: ReactNode }) {
  const { t } = useI18n();
  const [target, setTarget] = useState<AssignTarget | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const open = useCallback<Open>((tg) => setTarget(tg), []);

  useEffect(() => {
    if (!toast) return;
    const id = window.setTimeout(() => setToast(null), 5000);
    return () => window.clearTimeout(id);
  }, [toast]);

  const value = useMemo(() => open, [open]);
  return (
    <Ctx.Provider value={value}>
      {children}
      {target && (
        <CategoryAssignDialog
          target={target}
          onClose={() => setTarget(null)}
          onSaved={(n) => {
            setToast(t('assign.saved', { n }));
            notifyDataChanged();
          }}
        />
      )}
      <div className="toast-region" role="status" aria-live="polite">
        {toast && <div className="toast">{toast}</div>}
      </div>
    </Ctx.Provider>
  );
}

/** The name in a table cell, as a button that opens the dialog. */
export function AssignButton({ target, children }: { target: AssignTarget; children?: ReactNode }) {
  const { t } = useI18n();
  const open = useAssignCategory();
  const name = target.display ?? target.key;
  return (
    <button type="button" className="cell-link cell-ellipsis" title={t('assign.open', { name })} onClick={() => open(target)}>
      {children ?? name}
    </button>
  );
}
