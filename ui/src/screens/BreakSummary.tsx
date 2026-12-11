// The live break countdown, shared by Home and the Breaks screen.

import type { BreakState } from '../api/contracts';
import { Badge, Stat } from '../components';
import { useT } from '../i18n';

export function clock(secs: number): string {
  const s = Math.max(0, Math.round(secs));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

export function BreakSummary({ s, large }: { s: BreakState; large?: boolean }) {
  const t = useT();
  const cls = large ? 'tabular stat-xl' : 'tabular';
  let body;
  if (!s.enabled) body = <Stat label={t('breaks.title')} value={t('breaks.off')} />;
  else if (s.current)
    body = (
      <Stat
        label={t('breaks.onBreak', { kind: t(`breakKind.${s.current.kind}`) })}
        value={<span className={cls}>{clock(s.current.remaining_secs)}</span>}
        hint={t('breaks.remaining')}
      />
    );
  else if (s.upcoming)
    body = (
      <Stat
        label={t('breaks.nextIn', { kind: t(`breakKind.${s.upcoming.kind}`) })}
        value={<span className={cls}>{clock(s.upcoming.starts_in_secs)}</span>}
        hint={s.upcoming.postpone_count > 0 ? t('breaks.postponedTimes', { n: s.upcoming.postpone_count }) : t('breaks.activeTimeHint')}
      />
    );
  else body = <Stat label={t('breaks.title')} value={t('breaks.noneDue')} />;
  return (
    <div className="stack-sm">
      {body}
      <div className="badges">
        {s.dnd_active && <Badge tone="warning">{t('breaks.dndOn')}</Badge>}
        {s.quiet === 'fullscreen' && <Badge>{t('breaks.quietFullscreen')}</Badge>}
        {s.paused && <Badge>{t('status.paused')}</Badge>}
        {s.away && <Badge>{t('status.away')}</Badge>}
      </div>
    </div>
  );
}
