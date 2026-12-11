// Backend events (Tauri v1 emit_all). Outside Tauri, subscribing is a no-op.

import { listen } from '@tauri-apps/api/event';
import { isTauri } from '../api/invoke';

export type Unlisten = () => void;

export function onEvent<T>(name: string, handler: (payload: T) => void): Unlisten {
  if (!isTauri()) return () => undefined;
  let stop: Unlisten | null = null;
  let cancelled = false;
  listen<T>(name, (e) => handler(e.payload))
    .then((un) => {
      if (cancelled) un();
      else stop = un;
    })
    .catch(() => undefined);
  return () => {
    cancelled = true;
    stop?.();
  };
}
