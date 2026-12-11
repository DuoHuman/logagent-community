// Settings → Breaks: which kinds of break cover the whole screen.
// Saved through the settings layer (set_break_fullscreen) like the other
// settings; applies from the next break. Not a strict mode: the buttons
// and Esc keep working.

import { getConfig } from '../../api/commands';
import { api, BREAK_KINDS } from '../../api/contracts';
import { Toggle } from '../../components';
import { useConfigWrite } from '../../hooks/useConfigWrite';
import { useResource } from '../../hooks/useResource';
import { useT } from '../../i18n';

export function BreakFullscreenSettings() {
  const t = useT();
  const config = useResource(getConfig, []);
  const write = useConfigWrite(config.reload);
  const full = config.data?.breaks?.fullscreen;
  if (!full) return null;
  return (
    <div className="stack-sm">
      <p className="field-hint">{t('settings.breaks.fullscreenBreak.hint')}</p>
      {BREAK_KINDS.map((k) => (
        <Toggle
          key={k}
          label={t(`breakKind.${k}`)}
          checked={full[k]}
          disabled={write.busy}
          onChange={(v) => void write.run(() => api.setBreakFullscreen(k, v))}
        />
      ))}
      {write.error && <p className="form-error" role="alert">{t('settings.saveFailed', { error: write.error })}</p>}
    </div>
  );
}
