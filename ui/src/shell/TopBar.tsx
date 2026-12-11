import { Pause, Play } from 'lucide-react';
import { Button } from '../components';
import { useStatus } from '../hooks/useStatus';
import { useT } from '../i18n';
import type { AppStatus } from '../api/types';
import type { TFunction } from '../i18n';

type Tone = 'on' | 'paused' | 'away' | 'off';

export function describeStatus(s: AppStatus, t: TFunction): { tone: Tone; text: string } {
  const r = s.recorder;
  if (!r.platform_supported) return { tone: 'off', text: t('status.unsupported') };
  if (r.paused) return { tone: 'paused', text: t('status.paused') };
  if (r.away) return { tone: 'away', text: t('status.away') };
  if (r.current_app) return { tone: 'on', text: t('status.recordingApp', { app: r.current_app }) };
  return { tone: 'on', text: t('status.recording') };
}

export function TopBar({ title }: { title: string }) {
  const t = useT();
  const { status, toggling, toggleError, setTrackingEnabled } = useStatus();
  const data = status.data;

  let tone: Tone = 'off';
  let text = t('state.loading');
  if (data) ({ tone, text } = describeStatus(data, t));
  else if (status.status === 'unavailable') text = t('status.noBackend');
  else if (status.status === 'error') text = t('status.error');

  const paused = data?.recorder.paused ?? false;
  const canToggle = !!data && data.recorder.platform_supported;

  return (
    <header className="topbar">
      <div className="topbar-title">{title}</div>
      <div className="topbar-status" role="status" aria-live="polite">
        <span className={`dot dot-${tone}`} aria-hidden="true" />
        <span className="topbar-status-text">{text}</span>
        {toggleError && <span className="topbar-error">{t('status.toggleFailed')}</span>}
      </div>
      <Button
        size="sm"
        variant={paused ? 'primary' : 'secondary'}
        icon={paused ? <Play size={14} /> : <Pause size={14} />}
        disabled={!canToggle || toggling}
        onClick={() => void setTrackingEnabled(paused)}
      >
        {paused ? t('action.resume') : t('action.pause')}
      </Button>
    </header>
  );
}
