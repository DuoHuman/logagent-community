import { useEffect } from 'react';
import { EVENTS } from '../api/contracts';
import { onEvent } from '../lib/events';
import { playSound } from '../lib/sounds';

/**
 * Events whose sound the main window plays.
 *
 * The break window (public/break.html from feat/c4-breaks) already plays
 * break-warning, break-start and break-end itself, so the main window only
 * plays progress sounds; otherwise break sounds would play twice.
 */
export const MAIN_UI_SOUND_EVENTS = [EVENTS.levelUp, EVENTS.achievementUnlocked] as const;

export function useEventSounds(): void {
  useEffect(() => {
    const stops = MAIN_UI_SOUND_EVENTS.map((name) =>
      onEvent<{ sound: string | null }>(name, (p) => playSound(p?.sound ?? null)),
    );
    return () => stops.forEach((s) => s());
  }, []);
}
