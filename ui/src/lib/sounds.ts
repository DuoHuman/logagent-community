// Sounds named by the `sound` key of backend events: sounds/<key>.mp3,
// served from ui/public/sounds (copied to dist by Vite).

import type { SoundKey } from '../api/contracts';

export const SOUND_KEYS: readonly SoundKey[] = ['break-warning', 'break-start', 'break-end', 'achievement', 'level-up', 'streak'];

export function soundUrl(key: SoundKey): string {
  return `sounds/${key}.mp3`;
}

/** Plays the sound for a key; unknown keys and null are ignored. */
export function playSound(key: string | null | undefined): void {
  if (!key || !(SOUND_KEYS as readonly string[]).includes(key)) return;
  try {
    void new Audio(soundUrl(key as SoundKey)).play().catch(() => undefined);
  } catch {
    /* no audio in this environment */
  }
}
