// The ActivityWatch-compatible API is what the aw-watcher-web browser
// extension sends tabs to. When another program holds its port, browser
// sites are not recorded; this explains why and offers a way out.
//
// The official extension (store builds) always sends to 127.0.0.1:5600 and
// has no setting for the address. So moving this app to another port ends
// the conflict, but sites come back only when this app gets port 5600
// (the other program stops or moves) or when a build of the extension
// that points elsewhere is used.

import { useState } from 'react';
import { AlertTriangle } from 'lucide-react';
import { setActivitywatchPort } from '../api/commands';
import type { AwServerStatus } from '../api/types';
import { Button, Input } from '../components';
import { useStatus } from '../hooks/useStatus';
import { useT } from '../i18n';

/** The API is on, but could not take its port. */
export function awBlocked(aw: AwServerStatus | undefined): boolean {
  return !!aw && aw.enabled && !aw.listening;
}

/** The API listens, but not where the official extension sends. */
export function awOffExtensionPort(aw: AwServerStatus | undefined): boolean {
  return !!aw && aw.enabled && aw.listening && aw.port !== aw.extension_port;
}

function errText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

/** Retry the current port, or move to another one. */
export function AwPortControls({ aw }: { aw: AwServerStatus }) {
  const t = useT();
  const { status } = useStatus();
  const [port, setPort] = useState(String(aw.port === aw.extension_port ? aw.port + 1 : aw.extension_port));
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);

  const apply = async (p: number) => {
    setBusy(true);
    setMsg(null);
    try {
      const s = await setActivitywatchPort(p);
      setMsg({ ok: true, text: t('aw.moved', { port: s.port }) });
    } catch (e) {
      setMsg({ ok: false, text: errText(e) });
    } finally {
      setBusy(false);
      status.reload();
    }
  };
  const n = Number(port);
  const valid = Number.isInteger(n) && n >= 1024 && n <= 65535;

  return (
    <div className="aw-controls">
      <div className="toolbar">
        {!aw.listening && (
          <Button size="sm" disabled={busy} onClick={() => void apply(aw.port)}>
            {t('aw.retry', { port: aw.port })}
          </Button>
        )}
        <label className="aw-port">
          <span>{t('aw.portLabel')}</span>
          <Input inputMode="numeric" value={port} onChange={(e) => setPort(e.target.value.replace(/\D/g, '').slice(0, 5))} aria-invalid={!valid} />
        </label>
        <Button size="sm" variant="primary" disabled={busy || !valid} onClick={() => void apply(n)}>
          {t('aw.use')}
        </Button>
      </div>
      {msg && <p className={msg.ok ? 'notice' : 'form-error'} role={msg.ok ? 'status' : 'alert'}>{msg.text}</p>}
    </div>
  );
}

/** Banner for Home and Analytics → Sites. Renders nothing while the API
 *  works on the extension's port. */
export function AwPortBanner() {
  const t = useT();
  const { status } = useStatus();
  const aw = status.data?.activitywatch;
  if (!aw || !(awBlocked(aw) || awOffExtensionPort(aw))) return null;
  const blocked = awBlocked(aw);
  return (
    <div className="banner banner-warning" role="region" aria-label={t('aw.banner.label')}>
      <AlertTriangle size={18} aria-hidden="true" className="banner-icon" />
      <div className="banner-body">
        <p className="banner-title">
          {blocked
            ? aw.port_busy
              ? t('aw.busy.title', { port: aw.port })
              : t('aw.failed.title', { port: aw.port })
            : t('aw.moved.title', { port: aw.port })}
        </p>
        <p className="banner-text">
          {blocked ? t('aw.busy.text', { ext: aw.extension_port }) : t('aw.moved.text', { ext: aw.extension_port })}
        </p>
        <AwPortControls aw={aw} />
      </div>
    </div>
  );
}

/** Settings → System: how the browser extension connects, and the port
 *  controls when the API is blocked or away from the extension's port. */
export function AwSystemDetails({ aw }: { aw: AwServerStatus }) {
  const t = useT();
  if (!aw.enabled) return null;
  return (
    <div className="aw-details">
      {awBlocked(aw) && (
        <p className="form-error">{aw.port_busy ? t('aw.busy.title', { port: aw.port }) : t('aw.failed.title', { port: aw.port })}</p>
      )}
      <p className="field-hint">{t('aw.extension.hint', { ext: aw.extension_port })}</p>
      {(awBlocked(aw) || awOffExtensionPort(aw)) && <AwPortControls aw={aw} />}
    </div>
  );
}
